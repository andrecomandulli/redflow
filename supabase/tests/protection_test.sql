-- Protection checks for Redflow's online database.
--
-- Run this in a TEST project only. It plays three made-up people (A the admin, B a
-- teammate, C a stranger who never joined) plus someone not signed in, tries every way
-- of reaching someone else's data, and stops with "FAIL: ..." the moment one works.
-- Everything happens in one transaction that is rolled back, so it leaves nothing behind.

begin;

insert into auth.users (id, email) values
    ('00000000-0000-0000-0000-00000000000a', 'a@example.invalid'),
    ('00000000-0000-0000-0000-00000000000b', 'b@example.invalid'),
    ('00000000-0000-0000-0000-00000000000c', 'c@example.invalid');
-- A is made admin by hand, the way the real admin will be.
insert into public.profiles (user_id, name, is_admin) values ('00000000-0000-0000-0000-00000000000a', 'Admin A', true);
select private.seed_task_types('00000000-0000-0000-0000-00000000000a');

set local role authenticated;

-- ---------------------------------------------------------------- A, the admin
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","role":"authenticated"}', true);
do $$
declare p bigint; t bigint; c bigint;
begin
    perform public.admin_set_signup_code('correct horse battery staple');
    begin
        perform public.admin_set_signup_code('short');
        raise exception 'FAIL: a short sign-up code was accepted';
    exception when raise_exception then
        if sqlerrm like 'FAIL%' then raise; end if;
    end;
    insert into public.projects (name) values ('A project') returning id into p;
    insert into public.tasks (title, project_id, repeat, seasonal) values ('A task', p, 'daily', true) returning id into t;
    insert into public.task_steps (task_id, text) values (t, 'A step');
    insert into public.notes (title, body, project_id) values ('A note', 'secret', p);
    insert into public.pay_cycles (start_date, end_date) values ('2026-12-03', '2026-12-16') returning id into c;
    insert into public.time_entries (cycle_id, date, task_type, minutes) values (c, '2026-12-04', 'Other', 60);
    insert into public.invoice_lines (cycle_id, task_type, received_cents) values (c, 'Other', 1000);
    insert into public.rate_changes (effective_date, rate_cents) values ('2026-12-01', 2000);
    insert into public.pay_issues (cycle_id, date_noticed, issue_type, status) values (c, '2026-12-05', 'Late', 'Open');
    insert into public.settings (key, value) values ('off_season', '1');
    perform set_config('test.a_project', p::text, true);
    perform set_config('test.a_task', t::text, true);
    perform set_config('test.a_cycle', c::text, true);
    if (select count(*) from public.tasks) <> 1 then raise exception 'FAIL: A can''t see their own task'; end if;
    if (select count(*) from public.task_types) <> 6 then raise exception 'FAIL: A has no usual task types'; end if;
end $$;

-- ---------------------------------------------------------------- B joins
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000b","role":"authenticated"}', true);
do $$
begin
    if (select count(*) from public.tasks) <> 0 then raise exception 'FAIL: B sees tasks before joining'; end if;
    begin
        insert into public.tasks (title) values ('B before joining');
        raise exception 'FAIL: B saved a task before joining';
    exception when insufficient_privilege then null;
    end;
    if public.join_with_code('not the code at all') <> 'wrong' then raise exception 'FAIL: a wrong code was accepted'; end if;
    if public.join_with_code('correct horse battery staple', 'Bea') <> 'joined' then raise exception 'FAIL: the right code was refused'; end if;
    if public.join_with_code('correct horse battery staple') <> 'already' then raise exception 'FAIL: joining twice'; end if;
    if (select name from public.profiles) <> 'Bea' then raise exception 'FAIL: B''s name wasn''t saved'; end if;
    if (select count(*) from public.profiles) <> 1 then raise exception 'FAIL: B sees other people''s profiles'; end if;
    if (select count(*) from public.task_types) <> 6 then raise exception 'FAIL: B didn''t get the usual task types'; end if;
end $$;

-- ---------------------------------------------------------------- B can't reach A's data
do $$
declare n int;
begin
    if (select count(*) from public.projects) <> 0 then raise exception 'FAIL: B sees A''s projects'; end if;
    if (select count(*) from public.tasks) <> 0 then raise exception 'FAIL: B sees A''s tasks'; end if;
    if (select count(*) from public.task_steps) <> 0 then raise exception 'FAIL: B sees A''s steps'; end if;
    if (select count(*) from public.notes) <> 0 then raise exception 'FAIL: B sees A''s notes'; end if;
    if (select count(*) from public.pay_cycles) <> 0 then raise exception 'FAIL: B sees A''s pay cycles'; end if;
    if (select count(*) from public.time_entries) <> 0 then raise exception 'FAIL: B sees A''s hours'; end if;
    if (select count(*) from public.invoice_lines) <> 0 then raise exception 'FAIL: B sees A''s invoices'; end if;
    if (select count(*) from public.rate_changes) <> 0 then raise exception 'FAIL: B sees A''s rates'; end if;
    if (select count(*) from public.pay_issues) <> 0 then raise exception 'FAIL: B sees A''s pay issues'; end if;
    if (select count(*) from public.settings) <> 0 then raise exception 'FAIL: B sees A''s settings'; end if;

    update public.tasks set title = 'changed by B'; get diagnostics n = row_count;
    if n <> 0 then raise exception 'FAIL: B changed A''s tasks'; end if;
    update public.notes set body = 'changed by B'; get diagnostics n = row_count;
    if n <> 0 then raise exception 'FAIL: B changed A''s notes'; end if;
    delete from public.projects; get diagnostics n = row_count;
    if n <> 0 then raise exception 'FAIL: B deleted A''s projects'; end if;
    delete from public.time_entries; get diagnostics n = row_count;
    if n <> 0 then raise exception 'FAIL: B deleted A''s hours'; end if;
    delete from public.settings; get diagnostics n = row_count;
    if n <> 0 then raise exception 'FAIL: B deleted A''s settings'; end if;

    begin
        insert into public.tasks (user_id, title) values ('00000000-0000-0000-0000-00000000000a', 'planted by B');
        raise exception 'FAIL: B wrote a task into A''s space';
    exception when insufficient_privilege then null;
    end;
    begin
        insert into public.settings (user_id, key, value) values ('00000000-0000-0000-0000-00000000000a', 'off_season', '0');
        raise exception 'FAIL: B wrote a setting into A''s space';
    exception when insufficient_privilege then null;
    end;
    -- Linking to A's rows by number must fail too.
    begin
        insert into public.tasks (title, project_id) values ('B task in A project', current_setting('test.a_project')::bigint);
        raise exception 'FAIL: B put a task in A''s project';
    exception when foreign_key_violation then null;
    end;
    begin
        insert into public.task_steps (task_id, text) values (current_setting('test.a_task')::bigint, 'B step on A task');
        raise exception 'FAIL: B added a step to A''s task';
    exception when foreign_key_violation then null;
    end;
    begin
        insert into public.time_entries (cycle_id, date, task_type, minutes)
        values (current_setting('test.a_cycle')::bigint, '2026-12-04', 'Other', 30);
        raise exception 'FAIL: B logged hours in A''s pay cycle';
    exception when foreign_key_violation then null;
    end;

    -- B's own data works.
    insert into public.tasks (title) values ('B task');
    if (select count(*) from public.tasks) <> 1 then raise exception 'FAIL: B can''t see their own task'; end if;
end $$;

-- ---------------------------------------------------------------- B isn't the admin
do $$
begin
    begin
        update public.profiles set is_admin = true;
        raise exception 'FAIL: B made themselves admin';
    exception when insufficient_privilege then null;
    end;
    begin
        update public.profiles set removed_at = null;
        raise exception 'FAIL: B changed their removed mark';
    exception when insufficient_privilege then null;
    end;
    begin
        insert into public.profiles (user_id, name) values ('00000000-0000-0000-0000-00000000000c', 'planted');
        raise exception 'FAIL: B added a profile';
    exception when insufficient_privilege then null;
    end;
    begin
        perform public.admin_members();
        raise exception 'FAIL: B listed the members';
    exception when raise_exception then
        if sqlerrm not like 'Only the admin%' then raise; end if;
    end;
    begin
        perform public.admin_set_signup_code('a brand new code for B');
        raise exception 'FAIL: B changed the sign-up code';
    exception when raise_exception then
        if sqlerrm not like 'Only the admin%' then raise; end if;
    end;
    begin
        perform public.admin_set_removed('00000000-0000-0000-0000-00000000000a', true);
        raise exception 'FAIL: B removed the admin';
    exception when raise_exception then
        if sqlerrm not like 'Only the admin%' then raise; end if;
    end;
    update public.profiles set name = 'Bea B';
    if (select name from public.profiles) <> 'Bea B' then raise exception 'FAIL: B can''t rename themselves'; end if;
end $$;

-- ---------------------------------------------------------------- C guesses the code
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000c","role":"authenticated"}', true);
do $$
begin
    for i in 1..5 loop
        if public.join_with_code('guess number ' || i) <> 'wrong' then raise exception 'FAIL: a guess was accepted'; end if;
    end loop;
    if public.join_with_code('correct horse battery staple') <> 'wait' then
        raise exception 'FAIL: guessing wasn''t slowed down after 5 wrong tries';
    end if;
    if (select count(*) from public.tasks) <> 0 then raise exception 'FAIL: C sees tasks'; end if;
end $$;

-- ---------------------------------------------------------------- A removes B
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","role":"authenticated"}', true);
do $$
begin
    if (select count(*) from public.admin_members()) <> 2 then raise exception 'FAIL: the admin doesn''t see both members'; end if;
    if not exists (select 1 from public.admin_members() where email = 'b@example.invalid') then
        raise exception 'FAIL: the members list has no emails';
    end if;
    begin
        perform public.admin_set_removed('00000000-0000-0000-0000-00000000000a', true);
        raise exception 'FAIL: the admin removed themselves';
    exception when raise_exception then
        if sqlerrm like 'FAIL%' then raise; end if;
    end;
    perform public.admin_set_removed('00000000-0000-0000-0000-00000000000b', true);
    if (select count(*) from public.tasks) <> 1 then raise exception 'FAIL: the admin sees someone else''s tasks'; end if;
end $$;

select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000b","role":"authenticated"}', true);
do $$
begin
    if (select count(*) from public.tasks) <> 0 then raise exception 'FAIL: a removed person still sees their tasks'; end if;
    begin
        insert into public.tasks (title) values ('after removal');
        raise exception 'FAIL: a removed person saved a task';
    exception when insufficient_privilege then null;
    end;
    if public.join_with_code('correct horse battery staple') <> 'removed' then
        raise exception 'FAIL: a removed person joined again with the code';
    end if;
end $$;

-- ---------------------------------------------------------------- not signed in
select set_config('request.jwt.claims', '{"role":"anon"}', true);
set local role anon;
do $$
begin
    begin
        perform count(*) from public.tasks;
        raise exception 'FAIL: someone not signed in read tasks';
    exception when insufficient_privilege then null;
    end;
    begin
        perform public.join_with_code('correct horse battery staple');
        raise exception 'FAIL: someone not signed in called join';
    exception when insufficient_privilege then null;
    end;
    begin
        perform count(*) from public.profiles;
        raise exception 'FAIL: someone not signed in read profiles';
    exception when insufficient_privilege then null;
    end;
end $$;

select 'ALL PROTECTION CHECKS PASSED' as result;
rollback;
