-- Checks that the online task steps behave like Redflow's local ones (the tests in db.rs).
-- Run in the TEST project only. Plays one made-up person; stops with "FAIL: ..." at the
-- first difference. Everything is rolled back, so it leaves nothing behind.

begin;

insert into auth.users (id, email) values ('00000000-0000-0000-0000-00000000000a', 'a@example.invalid');
insert into public.profiles (user_id, name) values ('00000000-0000-0000-0000-00000000000a', 'A');
set local role authenticated;
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","role":"authenticated"}', true);

-- Next dates skip missed ones and fit short months.
do $$
declare c record; got date;
begin
    for c in select * from (values
        ('daily', '2026-12-04'::date, 4, '2026-12-04'::date, '2026-12-05'::date),
        ('daily', '2026-12-01', 1, '2026-12-04', '2026-12-05'),
        ('daily', '2026-12-06', 6, '2026-12-04', '2026-12-07'),
        ('weekdays', '2026-12-07', 7, '2026-12-07', '2026-12-08'),
        ('weekdays', '2026-12-04', 4, '2026-12-04', '2026-12-07'),
        ('weekdays', '2026-12-05', 5, '2026-12-05', '2026-12-07'),
        ('weekdays', '2026-12-01', 1, '2026-12-05', '2026-12-07'),
        ('weekly', '2026-12-04', 4, '2026-12-04', '2026-12-11'),
        ('weekly', '2026-11-30', 30, '2026-12-04', '2026-12-07'),
        ('weekly', '2026-11-20', 20, '2026-12-04', '2026-12-11'),
        ('weekly', '2026-12-10', 10, '2026-12-04', '2026-12-17'),
        ('monthly', '2026-12-04', 4, '2026-12-04', '2027-01-04'),
        ('monthly', '2027-01-31', 31, '2027-01-31', '2027-02-28'),
        ('monthly', '2027-02-28', 31, '2027-02-28', '2027-03-31'),
        ('monthly', '2028-01-30', 30, '2028-01-30', '2028-02-29'),
        ('monthly', '2026-09-15', 15, '2026-12-04', '2026-12-15'),
        ('monthly', '2026-09-02', 2, '2026-12-04', '2027-01-02'),
        ('monthly', '2027-01-20', 20, '2026-12-04', '2027-02-20')
    ) v (repeat, due, day, today, expected) loop
        got := public.next_due(c.repeat, c.due, c.day, c.today);
        if got is distinct from c.expected then
            raise exception 'FAIL: next date for % % on %: got %, expected %', c.repeat, c.due, c.today, got, c.expected;
        end if;
    end loop;
end $$;

-- Add, finish and reopen; a missing task says so.
do $$
declare t bigint; r record;
begin
    perform public.task_add('Write plan', 1::smallint, '2026-12-09', null, null, null, false);
    select * into r from public.tasks_list('UTC');
    t := r.id;
    if (r.priority, r.due_date) <> (1::smallint, '2026-12-09'::date) then raise exception 'FAIL: added task'; end if;
    perform public.task_set_done(t, true, '2026-12-09', '2026-12-09');
    select * into r from public.tasks_list('UTC');
    if not r.done or r.completed_on is null then raise exception 'FAIL: finishing'; end if;
    perform public.task_set_done(t, false, null, '2026-12-09');
    select * into r from public.tasks_list('UTC');
    if r.done or r.completed_on is not null then raise exception 'FAIL: reopening'; end if;
    begin
        perform public.task_set_done(-1, true, null, '2026-12-09');
        raise exception 'FAIL: finishing a missing task';
    exception when no_data_found then null;
    end;
    delete from public.tasks;
end $$;

-- Finishing a repeating task moves it and leaves a copy; a double click changes nothing;
-- reopening the copy moves it back.
do $$
declare t bigint; c bigint; n int;
begin
    perform public.task_add('Water plants', 2::smallint, '2026-12-04', null, 'weekly', null, false);
    select id into t from public.tasks;
    perform public.step_add(t, 'Kitchen');
    perform public.step_set_done((select id from public.task_steps), true);
    perform public.task_set_done(t, true, '2026-12-04', '2026-12-04');
    if (select due_date from public.tasks where id = t) <> '2026-12-11' then raise exception 'FAIL: repeating task didn''t move'; end if;
    select id into c from public.tasks where repeat_of = t;
    if (select due_date from public.tasks where id = c) <> '2026-12-04' or (select completed_at from public.tasks where id = c) is null then
        raise exception 'FAIL: no finished copy';
    end if;
    if (select done from public.task_steps) then raise exception 'FAIL: checklist didn''t start over'; end if;
    perform public.task_set_done(t, true, '2026-12-04', '2026-12-04');
    select count(*) into n from public.tasks;
    if n <> 2 or (select due_date from public.tasks where id = t) <> '2026-12-11' then raise exception 'FAIL: double click finished it again'; end if;
    perform public.task_set_done(c, false, '2026-12-04', '2026-12-04');
    select count(*) into n from public.tasks;
    if n <> 1 or (select due_date from public.tasks where id = t) <> '2026-12-04' then raise exception 'FAIL: reopening didn''t move it back'; end if;
    delete from public.tasks;
end $$;

-- Older copies, and copies of deleted tasks, reopen as ordinary tasks.
do $$
declare t bigint; c1 bigint; c2 bigint;
begin
    perform public.task_add('Stretch', 2::smallint, '2026-12-04', null, 'daily', null, false);
    select id into t from public.tasks;
    perform public.task_set_done(t, true, '2026-12-04', '2026-12-04');
    perform public.task_set_done(t, true, '2026-12-05', '2026-12-05');
    select min(id), max(id) into c1, c2 from public.tasks where repeat_of = t;
    perform public.task_set_done(c1, false, null, '2026-12-05');
    if (select count(*) from public.tasks where completed_at is null) <> 2 then raise exception 'FAIL: older copy'; end if;
    if (select due_date from public.tasks where id = t) <> '2026-12-06' then raise exception 'FAIL: older copy moved the task'; end if;
    perform public.task_delete(t);
    perform public.task_set_done(c2, false, null, '2026-12-05');
    if exists (select 1 from public.tasks where completed_at is not null or repeat is not null) then
        raise exception 'FAIL: copy of a deleted task';
    end if;
    delete from public.tasks;
end $$;

-- Repeating stops after the end date.
do $$
declare t bigint; s bigint;
begin
    perform public.task_add('Water', 2::smallint, '2026-12-04', null, 'weekly', '2026-12-11', false);
    select id into t from public.tasks;
    perform public.task_set_done(t, true, '2026-12-04', '2026-12-04');
    if (select (due_date, completed_at is null) from public.tasks where id = t) <> ('2026-12-11'::date, true) then
        raise exception 'FAIL: before the end date';
    end if;
    perform public.task_set_done(t, true, '2026-12-11', '2026-12-11');
    if (select count(*) from public.tasks) <> 2 or (select completed_at from public.tasks where id = t) is null then
        raise exception 'FAIL: past the end date it should just finish';
    end if;
    perform public.task_add('Standup', 2::smallint, null, null, 'weekdays', '2026-12-04', false);
    select id into s from public.tasks where title = 'Standup';
    update public.tasks set completed_at = '2026-12-03 10:00:00+00' where id = s;
    if public.reopen_daily('2026-12-04', 'UTC') <> 1 then raise exception 'FAIL: weekday task didn''t come back'; end if;
    update public.tasks set completed_at = '2026-12-04 10:00:00+00' where id = s;
    if public.reopen_daily('2026-12-07', 'UTC') <> 0 then raise exception 'FAIL: came back after its end date'; end if;
    delete from public.tasks;
end $$;

-- Daily tasks without a date come back each day, leaving a finished copy, checklist unticked.
do $$
declare t bigint;
begin
    perform public.task_add('Stretch', 2::smallint, null, null, 'daily', null, false);
    select id into t from public.tasks;
    perform public.step_add(t, 'Neck');
    perform public.step_set_done((select id from public.task_steps), true);
    update public.tasks set completed_at = '2026-12-03 10:00:00+00' where id = t;
    if public.reopen_daily('2026-12-03', 'UTC') <> 0 then raise exception 'FAIL: reopened on the same day'; end if;
    if public.reopen_daily('2026-12-04', 'UTC') <> 1 then raise exception 'FAIL: didn''t reopen the next day'; end if;
    if (select completed_at from public.tasks where id = t) is not null then raise exception 'FAIL: still finished'; end if;
    if (select count(*) from public.tasks where repeat_of = t and completed_at is not null and repeat is null) <> 1 then
        raise exception 'FAIL: no finished copy for the day';
    end if;
    if (select count(*) from public.completed_per_day('2026-12-01', '2026-12-31', 'UTC')) <> 1 then raise exception 'FAIL: day count'; end if;
    if (select done from public.task_steps) then raise exception 'FAIL: checklist still ticked'; end if;
    if public.reopen_daily('2026-12-04', 'UTC') <> 0 then raise exception 'FAIL: reopened twice'; end if;
    delete from public.tasks;
end $$;

-- Checklists belong to one task; a missing task or step says so.
do $$
declare t bigint; o bigint; s1 bigint; s2 bigint;
begin
    perform public.task_add('Clean', 2::smallint, '2026-12-04', null, 'weekly', null, false);
    perform public.task_add('Other', 2::smallint, null, null, null, null, false);
    select id into t from public.tasks where title = 'Clean';
    select id into o from public.tasks where title = 'Other';
    perform public.step_add(t, 'Kitchen');
    perform public.step_add(t, 'Bathroom');
    perform public.step_add(o, 'Only step');
    begin
        perform public.step_add(-1, 'Nowhere');
        raise exception 'FAIL: step on a missing task';
    exception when no_data_found then null;
    end;
    select id into s1 from public.task_steps where text = 'Kitchen';
    select id into s2 from public.task_steps where text = 'Bathroom';
    perform public.step_delete(s2);
    begin
        perform public.step_delete(s2);
        raise exception 'FAIL: deleted a step twice';
    exception when no_data_found then null;
    end;
    perform public.task_delete(o);
    if (select string_agg(text, ',' order by id) from public.task_steps) <> 'Kitchen' then raise exception 'FAIL: steps after deleting a task'; end if;
    delete from public.tasks;
end $$;

-- Changing the date to the end of a short month keeps the chosen day of the month.
do $$
declare t bigint;
begin
    perform public.task_add('Rent', 2::smallint, '2027-01-31', null, 'monthly', null, false);
    select id into t from public.tasks;
    perform public.task_set_done(t, true, '2027-01-31', '2027-01-31');
    perform public.task_update(t, 'Pay rent', 2::smallint, '2027-02-28', null, 'monthly', null, false);
    perform public.task_set_done(t, true, '2027-02-28', '2027-02-28');
    if (select due_date from public.tasks where id = t) <> '2027-03-31' then raise exception 'FAIL: lost the 31st'; end if;
    perform public.task_update(t, 'Pay rent', 2::smallint, '2027-03-05', null, 'monthly', null, false);
    perform public.task_set_done(t, true, '2027-03-05', '2027-03-05');
    if (select due_date from public.tasks where id = t) <> '2027-04-05' then raise exception 'FAIL: new day of the month'; end if;
    begin
        perform public.task_update(-1, 'Gone', 2::smallint, null, null, null, null, false);
        raise exception 'FAIL: updated a missing task';
    exception when no_data_found then null;
    end;
    delete from public.tasks;
end $$;

-- Finished tasks are counted by local day, in the person's time zone.
do $$
declare got text;
begin
    insert into public.tasks (title, completed_at) values
        ('a', '2026-12-01 15:00:00+00'), ('b', '2026-12-01 20:00:00+00'),
        ('c', '2026-12-03 03:00:00+00'), ('d', '2026-11-20 15:00:00+00'), ('e', null);
    select string_agg(day || '=' || count, ' ' order by day) into got
    from public.completed_per_day('2026-11-29', '2026-12-05', 'America/New_York');
    -- c, at 3 in the morning UTC, is still the 2nd in New York.
    if got <> '2026-12-01=2 2026-12-02=1' then raise exception 'FAIL: day counts were %', got; end if;
    delete from public.tasks;
end $$;

-- Urgent first and finished last.
do $$
declare got text;
begin
    perform public.task_add('finished', 1::smallint, '2020-01-01', null, null, null, false);
    perform public.task_set_done((select id from public.tasks), true, null, '2026-12-04');
    perform public.task_add('undated', 2::smallint, null, null, null, null, false);
    perform public.task_add('undated high', 1::smallint, null, null, null, null, false);
    perform public.task_add('later', 1::smallint, '2026-12-10', null, null, null, false);
    perform public.task_add('sooner low', 3::smallint, '2026-12-09', null, null, null, false);
    perform public.task_add('sooner high', 1::smallint, '2026-12-09', null, null, null, false);
    select string_agg(title, ',') into got from public.tasks_list('UTC');
    if got <> 'sooner high,sooner low,later,undated high,undated,finished' then raise exception 'FAIL: order was %', got; end if;
    delete from public.tasks;
end $$;

-- Off season pauses seasonal tasks and catches them up when it ends.
do $$
declare got text;
begin
    perform public.task_add('Class prep', 2::smallint, null, null, 'daily', null, true);
    perform public.task_add('Grade', 2::smallint, '2026-11-20', null, 'weekdays', null, true);
    perform public.task_add('Roll call', 2::smallint, '2026-11-20', null, 'daily', null, true);
    perform public.task_add('Stretch', 2::smallint, null, null, 'daily', null, false);
    if exists (select 1 from public.tasks_list('UTC') where paused) then raise exception 'FAIL: paused before off season'; end if;
    perform public.set_off_season(true, '2026-12-05');
    if not public.off_season_on() then raise exception 'FAIL: off season didn''t turn on'; end if;
    select string_agg(title, ',') into got from public.tasks_list('UTC') where paused;
    if got <> 'Grade,Roll call,Class prep' then raise exception 'FAIL: paused were %', got; end if;
    -- Off on a Saturday: the daily task comes to today, the weekday one to Monday.
    perform public.set_off_season(false, '2026-12-05');
    if public.off_season_on() or exists (select 1 from public.tasks_list('UTC') where paused) then raise exception 'FAIL: still paused'; end if;
    if (select due_date from public.tasks where title = 'Grade') <> '2026-12-07' then raise exception 'FAIL: weekday catch-up'; end if;
    if (select due_date from public.tasks where title = 'Roll call') <> '2026-12-05' then raise exception 'FAIL: daily catch-up'; end if;
    if (select due_date from public.tasks where title = 'Class prep') is not null then raise exception 'FAIL: undated got a date'; end if;
    delete from public.tasks;
end $$;

-- Projects: counts, unique names ignoring case, archiving, deleting keeps the tasks.
do $$
declare w bigint; e bigint; got text;
begin
    perform public.project_add('Website');
    perform public.project_add('Empty');
    select id into w from public.projects where name = 'Website';
    select id into e from public.projects where name = 'Empty';
    perform public.task_add('one', 2::smallint, null, w, null, null, false);
    perform public.task_add('two', 2::smallint, null, w, null, null, false);
    perform public.task_add('other', 2::smallint, null, null, null, null, false);
    perform public.task_set_done((select id from public.tasks where title = 'one'), true, null, '2026-12-04');
    select string_agg(name || ':' || total || '/' || done, ' ') into got from public.projects_list();
    if got <> 'Empty:0/0 Website:2/1' then raise exception 'FAIL: project counts were %', got; end if;
    begin
        perform public.project_add('website');
        raise exception 'FAIL: duplicate name allowed';
    exception when unique_violation then null;
    end;
    begin
        perform public.project_rename(e, 'WEBSITE');
        raise exception 'FAIL: renamed to a duplicate name';
    exception when unique_violation then null;
    end;
    perform public.project_rename(w, 'WebSite');
    perform public.project_set_archived(w, true);
    if not (select archived from public.projects_list() where id = w) then raise exception 'FAIL: archiving'; end if;
    perform public.project_set_archived(w, false);
    perform public.project_delete(w);
    begin
        perform public.project_delete(w);
        raise exception 'FAIL: deleted a project twice';
    exception when no_data_found then null;
    end;
    if (select count(*) from public.tasks where project_id is null) <> 3 then raise exception 'FAIL: deleting a project lost its tasks'; end if;
    begin
        perform public.task_add('lost', 2::smallint, null, w, null, null, false);
        raise exception 'FAIL: added a task to a deleted project';
    exception when foreign_key_violation then null;
    end;
end $$;

select 'ALL TASK CHECKS PASSED' as result;
rollback;
