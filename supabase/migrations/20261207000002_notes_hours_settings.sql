-- Phase 2c, the rest: notes, hours, task types and per-person settings online.
--
-- Reading: `snapshot` hands the app whole tables in the shapes of its local file, so the
-- app's own tested code reads them unchanged. Changes that take several steps at once are
-- functions here; simple ones go straight to the tables. Every function runs as the
-- person calling it (security invoker), so the rules in the foundations still keep each
-- person to their own rows.

-- ---------------------------------------------------------------- reading

-- Times in the local file's form: UTC, "YYYY-MM-DD HH:MM:SS".
create function private.stamp(at timestamptz) returns text
language sql immutable set search_path = ''
as $$ select to_char(at at time zone 'UTC', 'YYYY-MM-DD HH24:MI:SS') $$;
grant execute on function private.stamp(timestamptz) to authenticated;

-- The person's rows of the tables asked for, as {"table": [row, ...]}.
create function public.snapshot(p_tables text[]) returns jsonb
language plpgsql stable set search_path = ''
as $$
declare
    result jsonb := '{}';
    v_name text;
    v_rows jsonb;
begin
    foreach v_name in array p_tables loop
        v_rows := case v_name
            when 'projects' then (select jsonb_agg(jsonb_build_object(
                'id', r.id, 'name', r.name, 'created_at', private.stamp(r.created_at),
                'archived_at', private.stamp(r.archived_at))) from public.projects r)
            when 'tasks' then (select jsonb_agg(jsonb_build_object(
                'id', r.id, 'title', r.title, 'created_at', private.stamp(r.created_at),
                'completed_at', private.stamp(r.completed_at), 'priority', r.priority,
                'due_date', r.due_date, 'project_id', r.project_id, 'repeat', r.repeat,
                'repeat_day', r.repeat_day, 'repeat_of', r.repeat_of,
                'repeat_until', r.repeat_until, 'seasonal', r.seasonal)) from public.tasks r)
            when 'notes' then (select jsonb_agg(jsonb_build_object(
                'id', r.id, 'title', r.title, 'body', r.body, 'content', r.content,
                'color', r.color, 'project_id', r.project_id, 'task_id', r.task_id,
                'created_at', private.stamp(r.created_at),
                'updated_at', private.stamp(r.updated_at))) from public.notes r)
            when 'task_steps' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.task_steps r)
            when 'task_types' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.task_types r)
            when 'pay_cycles' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.pay_cycles r)
            when 'time_entries' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.time_entries r)
            when 'invoice_lines' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.invoice_lines r)
            when 'rate_changes' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.rate_changes r)
            when 'pay_issues' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.pay_issues r)
            when 'settings' then (select jsonb_agg(to_jsonb(r) - 'user_id') from public.settings r)
        end;
        if v_rows is null and v_name not in ('projects', 'tasks', 'notes', 'task_steps', 'task_types',
            'pay_cycles', 'time_entries', 'invoice_lines', 'rate_changes', 'pay_issues', 'settings') then
            raise exception 'Redflow has no table called %.', v_name;
        end if;
        result := result || jsonb_build_object(v_name, coalesce(v_rows, '[]'));
    end loop;
    return result;
end;
$$;

-- ---------------------------------------------------------------- notes

-- Notes, latest change first, with the name of what each is linked to. One note when p_id is given.
create function public.notes_list(p_tz text, p_id bigint default null)
returns table (
    id bigint, title text, body text, content text, color text, project_id bigint,
    task_id bigint, link_name text, updated_on date
)
language sql stable set search_path = ''
as $$
    select n.id, n.title, n.body, n.content, n.color, n.project_id, n.task_id,
           coalesce(p.name, t.title), (n.updated_at at time zone p_tz)::date
    from public.notes n
    left join public.projects p on p.id = n.project_id
    left join public.tasks t on t.id = n.task_id
    where p_id is null or n.id = p_id
    order by n.updated_at desc, n.id desc;
$$;

create function public.note_add(
    p_title text, p_body text, p_content text, p_project_id bigint, p_task_id bigint
) returns bigint
language sql set search_path = ''
as $$
    insert into public.notes (title, body, content, project_id, task_id)
    values (p_title, p_body, p_content, p_project_id, p_task_id)
    returning id;
$$;

create function public.note_update(
    p_id bigint, p_title text, p_body text, p_content text, p_project_id bigint, p_task_id bigint
) returns void
language plpgsql set search_path = ''
as $$
begin
    update public.notes set title = p_title, body = p_body, content = p_content,
        project_id = p_project_id, task_id = p_task_id, updated_at = now()
    where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

-- Only the text, for sticky notes: their link may have changed in the main window.
create function public.note_update_text(p_id bigint, p_title text, p_body text, p_content text) returns void
language plpgsql set search_path = ''
as $$
begin
    update public.notes set title = p_title, body = p_body, content = p_content, updated_at = now()
    where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

create function public.note_set_color(p_id bigint, p_color text) returns void
language plpgsql set search_path = ''
as $$
begin
    update public.notes set color = p_color where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

create function public.note_delete(p_id bigint) returns void
language plpgsql set search_path = ''
as $$
begin
    delete from public.notes where id = p_id;
    if not found then
        raise exception 'It no longer exists.' using errcode = 'P0002';
    end if;
end;
$$;

-- ---------------------------------------------------------------- hours

-- Adds the pay cycles that are missing, from [["start", "end"], ...].
create function public.cycles_keep(p_cycles jsonb) returns void
language sql set search_path = ''
as $$
    insert into public.pay_cycles (start_date, end_date)
    select (c ->> 0)::date, (c ->> 1)::date from jsonb_array_elements(p_cycles) c
    on conflict (user_id, start_date) do nothing;
$$;

-- Adds an entry (p_id null) or changes one, in the cycle p_start to p_end, which is
-- added if missing. Returns the cycle's id.
create function public.entry_save(
    p_id bigint, p_start date, p_end date, p_date date, p_type text, p_minutes integer, p_notes text
) returns bigint
language plpgsql set search_path = ''
as $$
declare
    v_cycle bigint;
begin
    insert into public.pay_cycles (start_date, end_date) values (p_start, p_end)
    on conflict (user_id, start_date) do nothing;
    select id into v_cycle from public.pay_cycles where start_date = p_start;
    if p_id is null then
        insert into public.time_entries (cycle_id, date, task_type, minutes, notes)
        values (v_cycle, p_date, p_type, p_minutes, p_notes);
    else
        update public.time_entries
        set cycle_id = v_cycle, date = p_date, task_type = p_type, minutes = p_minutes, notes = p_notes
        where id = p_id;
        if not found then
            raise exception 'It no longer exists.' using errcode = 'P0002';
        end if;
    end if;
    return v_cycle;
end;
$$;

-- Sets or clears a cycle's own rates. A new value also goes in the rate change log.
-- Returns false when the cycle is gone.
create function public.cycle_set_rates(p_id bigint, p_rate integer, p_local double precision) returns boolean
language plpgsql set search_path = ''
as $$
declare
    v_start date;
    v_rate integer;
    v_local double precision;
begin
    select start_date, rate_cents, local_rate into v_start, v_rate, v_local
    from public.pay_cycles where id = p_id for update;
    if not found then
        return false;
    end if;
    update public.pay_cycles set rate_cents = p_rate, local_rate = p_local where id = p_id;
    if (p_rate is not null and p_rate is distinct from v_rate)
        or (p_local is not null and p_local is distinct from v_local) then
        insert into public.rate_changes (effective_date, rate_cents, local_rate)
        values (v_start,
                case when p_rate is distinct from v_rate then p_rate end,
                case when p_local is distinct from v_local then p_local end);
    end if;
    return true;
end;
$$;

-- What was paid for one task type in one cycle; null clears it.
create function public.received_set(p_cycle_id bigint, p_type text, p_cents integer) returns void
language plpgsql set search_path = ''
as $$
begin
    if p_cents is null then
        delete from public.invoice_lines where cycle_id = p_cycle_id and task_type = p_type;
    else
        insert into public.invoice_lines (cycle_id, task_type, received_cents)
        values (p_cycle_id, p_type, p_cents)
        on conflict (cycle_id, task_type) do update set received_cents = excluded.received_cents;
    end if;
end;
$$;

-- ---------------------------------------------------------------- settings and name

-- Saves several settings at once from {"key": "value"}; a null value removes the key.
create function public.settings_set(p_values jsonb) returns void
language sql set search_path = ''
as $$
    delete from public.settings
    where key in (select k from jsonb_each(p_values) e (k, v) where jsonb_typeof(v) = 'null');
    insert into public.settings (key, value)
    select k, v #>> '{}' from jsonb_each(p_values) e (k, v) where jsonb_typeof(v) <> 'null'
    on conflict (user_id, key) do update set value = excluded.value;
$$;

-- The name the Dashboard greets you by. Returns it as saved.
create function public.profile_set_name(p_name text) returns text
language sql set search_path = ''
as $$
    update public.profiles set name = left(trim(p_name), 40)
    where user_id = (select auth.uid())
    returning name;
$$;

-- ---------------------------------------------------------------- task types

create function public.task_type_show(p_id bigint) returns void
language sql set search_path = ''
as $$
    update public.task_types
    set hidden = false, position = (select coalesce(max(position), -1) + 1 from public.task_types)
    where id = p_id;
$$;

-- Returns 'added', or 'shown' for a hidden one with that name.
create function public.task_type_add(p_name text) returns text
language plpgsql set search_path = ''
as $$
declare
    v_id bigint;
    v_hidden boolean;
begin
    select id, hidden into v_id, v_hidden from public.task_types where lower(name) = lower(p_name);
    if found then
        if v_hidden then
            perform public.task_type_show(v_id);
            return 'shown';
        end if;
        raise exception 'That task type is already in the list.';
    end if;
    insert into public.task_types (name, position)
    values (p_name, (select coalesce(max(position), -1) + 1 from public.task_types));
    return 'added';
end;
$$;

-- Renames a type everywhere it is used: entries, payments and the shift timer.
create function public.task_type_rename(p_id bigint, p_name text) returns text
language plpgsql set search_path = ''
as $$
declare
    v_old text;
begin
    select name into v_old from public.task_types where id = p_id;
    if not found then
        raise exception 'That task type no longer exists.';
    end if;
    if exists (select 1 from public.task_types where lower(name) = lower(p_name) and id <> p_id) then
        raise exception 'Another task type already has that name.';
    end if;
    update public.task_types set name = p_name where id = p_id;
    update public.time_entries set task_type = p_name where task_type = v_old;
    update public.invoice_lines set task_type = p_name where task_type = v_old;
    -- The shift timer is saved as "started|stopped|type".
    update public.settings
    set value = split_part(value, '|', 1) || '|' || split_part(value, '|', 2) || '|' || p_name
    where key = 'hours_timer' and split_part(value, '|', 3) = v_old;
    update public.settings set value = p_name where key = 'hours_timer_last_type' and value = v_old;
    return 'renamed';
end;
$$;

-- Moves a type one place up or down among the ones in use.
create function public.task_type_move(p_id bigint, p_up boolean) returns void
language plpgsql set search_path = ''
as $$
declare
    v_order bigint[];
    v_at integer;
    v_other integer;
begin
    select array_agg(id order by position, id) into v_order from public.task_types where not hidden;
    v_at := array_position(v_order, p_id);
    if v_at is null then
        return;
    end if;
    v_other := case when p_up then v_at - 1 else v_at + 1 end;
    if v_other < 1 or v_other > cardinality(v_order) then
        return;
    end if;
    v_order[v_at] := v_order[v_other];
    v_order[v_other] := p_id;
    update public.task_types t set position = o.pos - 1
    from unnest(v_order) with ordinality o (id, pos)
    where t.id = o.id;
end;
$$;

-- Deletes a type nothing is logged under, or hides one that has history.
-- Returns 'deleted' or 'hidden'.
create function public.task_type_remove(p_id bigint) returns text
language plpgsql set search_path = ''
as $$
declare
    v_name text;
    v_hidden boolean;
begin
    select name, hidden into v_name, v_hidden from public.task_types where id = p_id;
    if not found then
        raise exception 'That task type no longer exists.';
    end if;
    if not v_hidden and (select count(*) from public.task_types where not hidden) <= 1 then
        raise exception 'Keep at least one task type.';
    end if;
    if exists (select 1 from public.time_entries where task_type = v_name)
        or exists (select 1 from public.invoice_lines where task_type = v_name) then
        update public.task_types set hidden = true where id = p_id;
        return 'hidden';
    end if;
    delete from public.task_types where id = p_id;
    return 'deleted';
end;
$$;

-- ---------------------------------------------------------------- who may call them

do $$
declare f regprocedure;
begin
    for f in
        select p.oid::regprocedure from pg_proc p
        where p.pronamespace = 'public'::regnamespace
          and p.proname in ('snapshot', 'notes_list', 'note_add', 'note_update', 'note_update_text',
              'note_set_color', 'note_delete', 'cycles_keep', 'entry_save', 'cycle_set_rates',
              'received_set', 'settings_set', 'profile_set_name', 'task_type_show', 'task_type_add',
              'task_type_rename', 'task_type_move', 'task_type_remove')
    loop
        execute format('revoke all on function %s from public, anon', f);
        execute format('grant execute on function %s to authenticated', f);
    end loop;
end $$;
