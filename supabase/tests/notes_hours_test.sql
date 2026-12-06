-- Checks the online notes, hours, task type and settings steps (the tests in notes.rs,
-- hours_store.rs, task_types.rs and shift_timer.rs). Run in the TEST project only. Plays two
-- made-up people; stops with "FAIL: ..." at the first difference; everything is rolled back.

begin;

insert into auth.users (id, email) values
    ('00000000-0000-0000-0000-00000000000a', 'a@example.invalid'),
    ('00000000-0000-0000-0000-00000000000b', 'b@example.invalid');
insert into public.profiles (user_id, name) values
    ('00000000-0000-0000-0000-00000000000a', 'A'), ('00000000-0000-0000-0000-00000000000b', 'B');
insert into public.task_types (user_id, name, position)
select '00000000-0000-0000-0000-00000000000a', n, p - 1
from unnest(array['Orientation', 'Messaging Shift', 'Shadowing', 'Meetings', 'Elearning', 'Other']) with ordinality t (n, p);
set local role authenticated;
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","role":"authenticated"}', true);

-- Notes: add, change, link names, latest first, missing ones say so, links cleared on delete.
do $$
declare n1 bigint; n2 bigint; got text;
begin
    perform public.project_add('Website');
    perform public.task_add('Call Sam', 2::smallint, null, null, null, null, false);
    n1 := public.note_add('Ideas', '', null, null, null);
    n2 := public.note_add('Other', '', null, null, null);
    update public.notes set updated_at = '2020-01-01' where id = n2;
    perform public.note_update(n1, 'Plans', 'Line one' || chr(10) || 'café', '{}',
        (select id from public.projects), null);
    select title || '|' || body || '|' || link_name into got from public.notes_list('UTC', n1);
    if got <> 'Plans|Line one' || chr(10) || 'café|Website' then raise exception 'FAIL: note saved as %', got; end if;
    select string_agg(title, ',') into got from public.notes_list('UTC');
    if got <> 'Plans,Other' then raise exception 'FAIL: note order %', got; end if;
    perform public.note_update_text(n2, 'Renamed', 'x', null);
    perform public.note_set_color(n2, 'blue');
    if (select color from public.notes where id = n2) <> 'blue' then raise exception 'FAIL: color'; end if;
    perform public.note_update(n2, 'Renamed', 'x', null, null, (select id from public.tasks));
    perform public.project_delete((select id from public.projects));
    perform public.task_delete((select id from public.tasks));
    if exists (select 1 from public.notes where project_id is not null or task_id is not null) then
        raise exception 'FAIL: links kept after delete';
    end if;
    perform public.note_delete(n1);
    begin
        perform public.note_delete(n1);
        raise exception 'FAIL: deleted twice';
    exception when no_data_found then null;
    end;
    begin
        perform public.note_add('Both', '', null, 1, 1);
        raise exception 'FAIL: two links';
    exception when check_violation or foreign_key_violation then null;
    end;
end $$;

-- Hours: cycles kept once, entries find (or add) their cycle, rates logged only when new.
do $$
declare c bigint; c2 bigint; got jsonb;
begin
    perform public.cycles_keep('[["2026-11-24","2026-12-08"],["2026-12-09","2026-12-23"]]');
    perform public.cycles_keep('[["2026-11-24","2026-12-08"]]');
    if (select count(*) from public.pay_cycles) <> 2 then raise exception 'FAIL: cycles kept twice'; end if;
    c := public.entry_save(null, '2026-11-24', '2026-12-08', '2026-12-05', 'Messaging Shift', 150, '');
    if c <> (select id from public.pay_cycles where start_date = '2026-11-24') then raise exception 'FAIL: wrong cycle'; end if;
    c2 := public.entry_save(null, '2026-06-24', '2026-07-08', '2026-06-30', 'Orientation', 60, 'first');
    if (select count(*) from public.pay_cycles) <> 3 then raise exception 'FAIL: new cycle not added'; end if;
    perform public.entry_save((select id from public.time_entries where notes = 'first'),
        '2026-11-24', '2026-12-08', '2026-12-01', 'Meetings', 90, 'moved');
    if (select cycle_id from public.time_entries where notes = 'moved') <> c then raise exception 'FAIL: entry not moved'; end if;
    begin
        perform public.entry_save(-1, '2026-11-24', '2026-12-08', '2026-12-01', 'Meetings', 1, '');
        raise exception 'FAIL: changed a missing entry';
    exception when no_data_found then null;
    end;
    if not public.cycle_set_rates(c, 1500, 56.0) then raise exception 'FAIL: rates'; end if;
    perform public.cycle_set_rates(c, 1500, 56.0);
    perform public.cycle_set_rates(c, 1600, 56.0);
    if (select string_agg(coalesce(rate_cents::text, '-') || '/' || coalesce(local_rate::text, '-'), ' ' order by id)
        from public.rate_changes) <> '1500/56 1600/-' then
        raise exception 'FAIL: rate log';
    end if;
    if public.cycle_set_rates(-1, 1, null) then raise exception 'FAIL: rates on a missing cycle'; end if;
    perform public.received_set(c, 'Meetings', 2500);
    perform public.received_set(c, 'Meetings', 2600);
    if (select received_cents from public.invoice_lines) <> 2600 then raise exception 'FAIL: received'; end if;
    perform public.received_set(c, 'Meetings', null);
    if exists (select 1 from public.invoice_lines) then raise exception 'FAIL: received not cleared'; end if;
    perform public.received_set(c, 'Meetings', 100);
    got := public.snapshot(array['pay_cycles', 'time_entries', 'invoice_lines', 'tasks']);
    if jsonb_array_length(got -> 'time_entries') <> 2 or got -> 'invoice_lines' -> 0 ->> 'cycle_id' is null
        or got -> 'time_entries' -> 0 ? 'user_id' or jsonb_array_length(got -> 'tasks') <> 0 then
        raise exception 'FAIL: snapshot %', got;
    end if;
    begin
        perform public.snapshot(array['secrets']);
        raise exception 'FAIL: unknown table';
    exception when raise_exception then
        if sqlerrm like 'FAIL%' then raise; end if;
    end;
end $$;

-- Task types: add, show a hidden one, rename everywhere, move, keep one, hide when used.
do $$
declare m bigint; o bigint; got text;
begin
    perform public.settings_set('{"hours_timer": "5||Meetings", "hours_timer_last_type": "Meetings", "gone": null}');
    if public.task_type_add('Training') <> 'added' then raise exception 'FAIL: add'; end if;
    begin
        perform public.task_type_add('training');
        raise exception 'FAIL: added twice';
    exception when raise_exception then
        if sqlerrm <> 'That task type is already in the list.' then raise; end if;
    end;
    select id into m from public.task_types where name = 'Meetings';
    if public.task_type_rename(m, 'Team meetings') <> 'renamed' then raise exception 'FAIL: rename'; end if;
    if exists (select 1 from public.time_entries where task_type = 'Meetings')
        or (select task_type from public.invoice_lines) <> 'Team meetings'
        or (select value from public.settings where key = 'hours_timer') <> '5||Team meetings'
        or (select value from public.settings where key = 'hours_timer_last_type') <> 'Team meetings' then
        raise exception 'FAIL: rename missed something';
    end if;
    begin
        perform public.task_type_rename(m, 'other');
        raise exception 'FAIL: renamed to a taken name';
    exception when raise_exception then
        if sqlerrm <> 'Another task type already has that name.' then raise; end if;
    end;
    perform public.task_type_move((select id from public.task_types where name = 'Training'), true);
    perform public.task_type_move((select id from public.task_types where name = 'Orientation'), true);
    select string_agg(name, ',' order by position, id) into got from public.task_types where not hidden;
    if got <> 'Orientation,Messaging Shift,Shadowing,Team meetings,Elearning,Training,Other' then
        raise exception 'FAIL: order %', got;
    end if;
    if public.task_type_remove(m) <> 'hidden' then raise exception 'FAIL: used type deleted'; end if;
    select id into o from public.task_types where name = 'Other';
    if public.task_type_remove(o) <> 'deleted' then raise exception 'FAIL: unused type kept'; end if;
    if public.task_type_add('TEAM MEETINGS') <> 'shown' then raise exception 'FAIL: hidden not shown'; end if;
    if (select name from public.task_types order by position desc limit 1) <> 'Team meetings' then
        raise exception 'FAIL: shown type not last';
    end if;
    delete from public.task_types where name not in ('Elearning');
    begin
        perform public.task_type_remove((select id from public.task_types));
        raise exception 'FAIL: removed the last one';
    exception when raise_exception then
        if sqlerrm <> 'Keep at least one task type.' then raise; end if;
    end;
    perform public.settings_set('{"hours_timer": null}');
    if exists (select 1 from public.settings where key = 'hours_timer') then raise exception 'FAIL: setting not removed'; end if;
    if public.profile_set_name('  Andrea  ') <> 'Andrea' then raise exception 'FAIL: name'; end if;
end $$;

-- The second person sees none of it, and can't change it.
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000b","role":"authenticated"}', true);
do $$
declare got jsonb;
begin
    got := public.snapshot(array['projects', 'tasks', 'notes', 'task_steps', 'task_types', 'pay_cycles',
        'time_entries', 'invoice_lines', 'rate_changes', 'pay_issues', 'settings']);
    if (select count(*) from jsonb_object_keys(got)) <> 11
        or exists (select 1 from jsonb_each(got) e (k, v) where jsonb_array_length(v) > 0) then
        raise exception 'FAIL: B sees %', got;
    end if;
    if exists (select 1 from public.notes_list('UTC')) then raise exception 'FAIL: B sees notes'; end if;
    perform public.settings_set('{"hours_timer": null}');
    begin
        perform public.note_delete((select min(id) from public.notes));
        raise exception 'FAIL: B deleted a note';
    exception when no_data_found then null;
    end;
    if public.cycle_set_rates((select min(id) from public.pay_cycles), 1, null) then raise exception 'FAIL: B set a rate'; end if;
end $$;
reset role;
do $$ begin
    if not exists (select 1 from public.settings where user_id = '00000000-0000-0000-0000-00000000000a' and key = 'hours_timer_last_type')
        or not exists (select 1 from public.notes where user_id = '00000000-0000-0000-0000-00000000000a') then
        raise exception 'FAIL: B changed A''s data';
    end if;
end $$;

select 'ALL NOTES AND HOURS CHECKS PASSED' as result;
rollback;
