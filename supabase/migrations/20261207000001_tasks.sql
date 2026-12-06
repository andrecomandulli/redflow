-- Tasks, checklists, projects and off season, as database steps Redflow calls by name.
--
-- Each one mirrors what Redflow did in its local file, and runs as one step: it either fully
-- happens or doesn't happen. They run as the signed-in person (security invoker), so the
-- table rules still let them touch only that person's rows. Days are the person's local
-- days: Redflow sends `today` and its time zone.

-- ---------------------------------------------------------------- off season

create function public.off_season_on() returns boolean
language sql stable set search_path = ''
as $$
    select exists (
        select 1 from public.settings
        where user_id = (select auth.uid()) and key = 'off_season' and value = '1'
    );
$$;

-- Turning it off brings dated seasonal tasks that fell behind up to today (a weekday task
-- to Monday at the weekend), so they don't all show as overdue.
create function public.set_off_season(p_on boolean, p_today date) returns void
language plpgsql set search_path = ''
as $$
begin
    if p_on then
        insert into public.settings (key, value) values ('off_season', '1')
        on conflict (user_id, key) do update set value = '1';
        return;
    end if;
    delete from public.settings where user_id = (select auth.uid()) and key = 'off_season';
    update public.tasks set due_date = case
            when repeat = 'weekdays' and extract(dow from p_today) = 6 then p_today + 2
            when repeat = 'weekdays' and extract(dow from p_today) = 0 then p_today + 1
            else p_today end
    where seasonal and completed_at is null and repeat in ('daily', 'weekdays')
      and due_date < p_today and (repeat_until is null or repeat_until >= p_today);
end;
$$;

-- ---------------------------------------------------------------- reading tasks

-- Every unfinished task, plus the finished ones from today and the latest 100.
-- Most urgent first; finished tasks last, newest first.
create function public.tasks_list(p_tz text)
returns table (
    id bigint, title text, priority smallint, due_date date, done boolean, completed_on date,
    project_id bigint, repeat text, repeat_day smallint, repeat_until date, seasonal boolean, paused boolean
)
language sql stable set search_path = ''
as $$
    with recent as (
        select r.id from public.tasks r where r.completed_at is not null
        order by r.completed_at desc limit 100
    ), paused as (select public.off_season_on() as is_on)
    select t.id, t.title, t.priority, t.due_date, t.completed_at is not null,
           (t.completed_at at time zone p_tz)::date, t.project_id, t.repeat, t.repeat_day,
           t.repeat_until, t.seasonal, t.seasonal and (select is_on from paused)
    from public.tasks t
    where t.completed_at is null
       or (t.completed_at at time zone p_tz)::date = (now() at time zone p_tz)::date
       or t.id in (select r.id from recent r)
    order by t.completed_at is not null, t.completed_at desc, t.due_date is null, t.due_date, t.priority, t.id;
$$;

-- How many tasks were finished on each local day from `p_from` to `p_to`. Days with none are left out.
create function public.completed_per_day(p_from date, p_to date, p_tz text)
returns table (day text, count bigint)
language sql stable set search_path = ''
as $$
    select to_char(d, 'YYYY-MM-DD'), count(*)
    from (select (completed_at at time zone p_tz)::date as d from public.tasks where completed_at is not null) x
    where d between p_from and p_to
    group by d order by d;
$$;

-- ---------------------------------------------------------------- changing tasks

create function public.task_add(
    p_title text, p_priority smallint, p_due_date date, p_project_id bigint,
    p_repeat text, p_repeat_until date, p_seasonal boolean
) returns void
language sql set search_path = ''
as $$
    insert into public.tasks (title, priority, due_date, project_id, repeat, repeat_day, repeat_until, seasonal)
    values (p_title, p_priority, p_due_date, p_project_id, p_repeat,
            extract(day from p_due_date)::smallint, p_repeat_until, p_seasonal);
$$;

-- The day of the month a monthly task returns to stays as chosen unless the date or repeat changes.
create function public.task_update(
    p_id bigint, p_title text, p_priority smallint, p_due_date date, p_project_id bigint,
    p_repeat text, p_repeat_until date, p_seasonal boolean
) returns void
language plpgsql set search_path = ''
as $$
begin
    update public.tasks set
        title = p_title, priority = p_priority, due_date = p_due_date, project_id = p_project_id,
        repeat = p_repeat,
        repeat_day = case when due_date is not distinct from p_due_date and repeat is not distinct from p_repeat
                          then repeat_day else extract(day from p_due_date)::smallint end,
        repeat_until = p_repeat_until, seasonal = p_seasonal
    where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

create function public.task_delete(p_id bigint) returns void
language plpgsql set search_path = ''
as $$
begin
    delete from public.tasks where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

-- The first date after both `p_due` and `p_today`. Missed dates are skipped.
create function public.next_due(p_repeat text, p_due date, p_day integer, p_today date) returns date
language plpgsql immutable set search_path = ''
as $$
declare
    base date := greatest(p_due, p_today);
    v_next date;
begin
    case p_repeat
    when 'daily' then
        return base + 1;
    when 'weekdays' then
        -- The next day, moved on to Monday when it is a Saturday or Sunday.
        v_next := base + 1;
        return v_next + case extract(dow from v_next) when 6 then 2 when 0 then 1 else 0 end;
    when 'weekly' then
        return p_due + 7 * (1 + greatest(0, (p_today - p_due) / 7));
    else
        -- This month of the later date if its day is still to come, otherwise the month after.
        -- A month that is too short uses its last day.
        select min(d) into v_next from (
            select least(first + (p_day - 1), (first + interval '1 month' - interval '1 day')::date) as d
            from (values (date_trunc('month', base)::date),
                         ((date_trunc('month', base) + interval '1 month')::date)) as m (first)
        ) days where d > base;
        return v_next;
    end case;
end;
$$;

-- Finishes or reopens a task.
--
-- Finishing a repeating task leaves a finished copy behind and moves the task itself to its
-- next date, so its notes stay with it. `p_due` is the date the person saw: a second click
-- that arrives after the move is ignored instead of finishing the next date too.
-- Reopening the latest copy of a task that still repeats undoes the move; older copies
-- reopen as ordinary tasks.
create function public.task_set_done(p_id bigint, p_done boolean, p_due date, p_today date) returns void
language plpgsql set search_path = ''
as $$
declare
    r record;
    v_next date;
    v_original bigint;
begin
    if p_done then
        select t.repeat, t.due_date, t.repeat_day, t.repeat_until into r from public.tasks t
        where t.id = p_id and t.completed_at is null and t.repeat is not null and t.due_date is not null
        for update;
        if found then
            v_next := public.next_due(r.repeat, r.due_date, r.repeat_day, p_today);
            -- Past its end date the task is simply finished, below.
            if r.repeat_until is null or v_next <= r.repeat_until then
                if p_due is not distinct from r.due_date then
                    insert into public.tasks (title, priority, due_date, project_id, completed_at, repeat_of)
                    select title, priority, due_date, project_id, now(), id from public.tasks where id = p_id;
                    update public.tasks set due_date = v_next where id = p_id;
                    -- The checklist starts over for the next time.
                    update public.task_steps set done = false where task_id = p_id;
                end if;
                return;
            end if;
        end if;
    else
        select t.id into v_original from public.tasks c join public.tasks t on t.id = c.repeat_of
        where c.id = p_id and c.completed_at is not null and t.repeat is not null and t.completed_at is null
          and c.id = (select max(x.id) from public.tasks x where x.repeat_of = t.id);
        if found then
            update public.tasks set due_date = (select due_date from public.tasks where id = p_id) where id = v_original;
            -- A note may have been linked to the copy.
            update public.notes set task_id = v_original where task_id = p_id;
            delete from public.tasks where id = p_id;
            return;
        end if;
    end if;
    update public.tasks set completed_at = case when p_done then now() end,
                            repeat_of = case when p_done then repeat_of end
    where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

-- Brings back every-day and every-weekday tasks without a date that were finished before
-- today and haven't reached their end date: each one leaves a finished copy for that day
-- (so the weekly counts keep it) and opens again, with its checklist unticked.
create function public.reopen_daily(p_today date, p_tz text) returns integer
language plpgsql set search_path = ''
as $$
declare
    ids bigint[];
begin
    select coalesce(array_agg(id), '{}') into ids from public.tasks
    where repeat in ('daily', 'weekdays') and due_date is null and completed_at is not null
      and (completed_at at time zone p_tz)::date < p_today
      and (repeat_until is null or repeat_until >= p_today);
    if cardinality(ids) = 0 then
        return 0;
    end if;
    insert into public.tasks (title, priority, project_id, completed_at, repeat_of)
    select title, priority, project_id, completed_at, id from public.tasks where id = any (ids);
    update public.task_steps set done = false where task_id = any (ids);
    update public.tasks set completed_at = null where id = any (ids);
    return cardinality(ids);
end;
$$;

-- ---------------------------------------------------------------- checklists

create function public.step_add(p_task_id bigint, p_text text) returns void
language plpgsql set search_path = ''
as $$
begin
    insert into public.task_steps (task_id, text) select id, p_text from public.tasks where id = p_task_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

create function public.step_set_done(p_id bigint, p_done boolean) returns void
language plpgsql set search_path = ''
as $$
begin
    update public.task_steps set done = p_done where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

create function public.step_delete(p_id bigint) returns void
language plpgsql set search_path = ''
as $$
begin
    delete from public.task_steps where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

-- ---------------------------------------------------------------- projects

-- Every project by name, with counts that include all of its tasks.
create function public.projects_list()
returns table (id bigint, name text, total bigint, done bigint, archived boolean)
language sql stable set search_path = ''
as $$
    select p.id, p.name, count(t.id), count(t.completed_at), p.archived_at is not null
    from public.projects p left join public.tasks t on t.project_id = p.id
    group by p.id
    order by lower(p.name), p.name;
$$;

create function public.project_add(p_name text) returns void
language sql set search_path = ''
as $$
    insert into public.projects (name) values (p_name);
$$;

create function public.project_rename(p_id bigint, p_name text) returns void
language plpgsql set search_path = ''
as $$
begin
    update public.projects set name = p_name where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

create function public.project_set_archived(p_id bigint, p_archived boolean) returns void
language plpgsql set search_path = ''
as $$
begin
    update public.projects set archived_at = case when p_archived then coalesce(archived_at, now()) end
    where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

-- Removes the project and keeps its tasks, which then have no project.
create function public.project_delete(p_id bigint) returns void
language plpgsql set search_path = ''
as $$
begin
    delete from public.projects where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

-- ---------------------------------------------------------------- who may call them

do $$
declare f text;
begin
    foreach f in array array[
        'off_season_on()', 'set_off_season(boolean, date)', 'tasks_list(text)',
        'completed_per_day(date, date, text)',
        'task_add(text, smallint, date, bigint, text, date, boolean)',
        'task_update(bigint, text, smallint, date, bigint, text, date, boolean)',
        'task_delete(bigint)', 'next_due(text, date, integer, date)',
        'task_set_done(bigint, boolean, date, date)', 'reopen_daily(date, text)',
        'step_add(bigint, text)', 'step_set_done(bigint, boolean)', 'step_delete(bigint)',
        'projects_list()', 'project_add(text)', 'project_rename(bigint, text)',
        'project_set_archived(bigint, boolean)', 'project_delete(bigint)'
    ] loop
        execute format('revoke all on function public.%s from public, anon', f);
        execute format('grant execute on function public.%s to authenticated', f);
    end loop;
end $$;
