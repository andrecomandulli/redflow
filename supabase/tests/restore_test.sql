-- Checks restoring a backup (restore_everything). Run in the TEST project only; rolled back.

begin;

insert into auth.users (id, email) values
    ('00000000-0000-0000-0000-00000000000a', 'a@example.invalid'),
    ('00000000-0000-0000-0000-00000000000b', 'b@example.invalid');
insert into public.profiles (user_id, name) values
    ('00000000-0000-0000-0000-00000000000a', 'Before'),
    ('00000000-0000-0000-0000-00000000000b', 'Bee');
-- What A has now, and what B has, which a restore by A must never touch.
insert into public.projects (user_id, name) values
    ('00000000-0000-0000-0000-00000000000a', 'Old project'),
    ('00000000-0000-0000-0000-00000000000b', 'B project');
insert into public.tasks (user_id, title) values
    ('00000000-0000-0000-0000-00000000000a', 'Added after the backup'),
    ('00000000-0000-0000-0000-00000000000b', 'B task');
insert into public.tasks (user_id, title, repeat_of)
select '00000000-0000-0000-0000-00000000000a', 'Copy', id from public.tasks where title = 'Added after the backup';
insert into public.task_types (user_id, name, position) values
    ('00000000-0000-0000-0000-00000000000a', 'Old type', 0),
    ('00000000-0000-0000-0000-00000000000b', 'B type', 0);
insert into public.settings (user_id, key, value) values
    ('00000000-0000-0000-0000-00000000000a', 'hours_timer', '{"running":true}'),
    ('00000000-0000-0000-0000-00000000000a', 'off_season', '1');
set local role authenticated;
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","role":"authenticated"}', true);

do $$
declare
    data jsonb := '{
        "name": "Red",
        "projects": [{"id": 50, "name": "Website", "created_at": "2026-12-01 10:00:00", "archived_at": null}],
        "tasks": [{"id": 12, "title": "Weekly", "created_at": "2026-12-01 10:00:00", "completed_at": null,
                   "priority": 1, "due_date": "2026-12-09", "project_id": 50, "repeat": "weekly", "repeat_day": 9,
                   "repeat_of": null, "repeat_until": null, "seasonal": 0}],
        "task_steps": [], "notes": [],
        "task_types": [{"id": 3, "name": "Meetings", "position": 0, "hidden": 0}],
        "pay_cycles": [{"id": 30, "start_date": "2026-11-24", "end_date": "2026-12-08", "rate_cents": 1500,
                        "local_rate": null, "date_paid": null}],
        "time_entries": [{"id": 1, "cycle_id": 30, "date": "2026-12-01", "task_type": "Meetings", "minutes": 90, "notes": ""}],
        "invoice_lines": [], "rate_changes": [], "pay_issues": [],
        "settings": [{"key": "hours_local_name", "value": "PHP"}, {"key": "hours_timer", "value": "{}"}]
    }';
    broken jsonb;
begin
    perform public.restore_everything(data);
    if (select string_agg(title, ',') from public.tasks) <> 'Weekly' then raise exception 'FAIL: tasks %', (select string_agg(title, ',') from public.tasks); end if;
    if (select p.name from public.tasks t join public.projects p on p.id = t.project_id) <> 'Website' then raise exception 'FAIL: project link'; end if;
    if (select string_agg(name, ',') from public.task_types) <> 'Meetings' then raise exception 'FAIL: task types'; end if;
    if (select cycle_id from public.time_entries) <> (select id from public.pay_cycles) then raise exception 'FAIL: hours link'; end if;
    if exists (select 1 from public.settings where key = 'off_season') then raise exception 'FAIL: off season stayed'; end if;
    if (select value from public.settings where key = 'hours_timer') <> '{"running":true}' then raise exception 'FAIL: timer changed'; end if;
    if (select value from public.settings where key = 'hours_local_name') <> 'PHP' then raise exception 'FAIL: settings'; end if;
    if (select name from public.profiles) <> 'Red' then raise exception 'FAIL: name'; end if;

    -- A restore that fails partway changes nothing.
    broken := jsonb_set(data, '{time_entries,0,minutes}', '"lots"');
    begin
        perform public.restore_everything(broken);
        raise exception 'FAIL: broken backup restored';
    exception when invalid_text_representation then null;
    end;
    if (select string_agg(title, ',') from public.tasks) <> 'Weekly' then raise exception 'FAIL: half a restore was kept'; end if;
end $$;

-- Person B's data is all still there.
reset role;
do $$
begin
    if (select count(*) from public.tasks where user_id = '00000000-0000-0000-0000-00000000000b') <> 1
        or (select count(*) from public.projects where user_id = '00000000-0000-0000-0000-00000000000b') <> 1
        or (select count(*) from public.task_types where user_id = '00000000-0000-0000-0000-00000000000b') <> 1 then
        raise exception 'FAIL: person B was touched';
    end if;
end $$;

select 'ALL RESTORE CHECKS PASSED' as result;
rollback;
