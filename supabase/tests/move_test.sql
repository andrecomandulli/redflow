-- Checks the one-time move (import_everything). Run in the TEST project only; rolled back.

begin;

insert into auth.users (id, email) values ('00000000-0000-0000-0000-00000000000a', 'a@example.invalid');
insert into public.profiles (user_id, name) values ('00000000-0000-0000-0000-00000000000a', '');
insert into public.task_types (user_id, name, position)
values ('00000000-0000-0000-0000-00000000000a', 'Starting type', 0);
insert into public.pay_cycles (user_id, start_date, end_date)
values ('00000000-0000-0000-0000-00000000000a', '2026-11-24', '2026-12-08');
set local role authenticated;
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","role":"authenticated"}', true);

do $$
declare
    data jsonb := '{
        "name": "  Red  ",
        "projects": [{"id": 50, "name": "Website", "created_at": "2026-12-01 10:00:00", "archived_at": null}],
        "tasks": [
            {"id": 9, "title": "Copy", "created_at": "2026-12-01 10:00:00", "completed_at": "2026-12-02 15:00:00",
             "priority": 2, "due_date": "2026-12-02", "project_id": null, "repeat": null, "repeat_day": null,
             "repeat_of": 12, "repeat_until": null, "seasonal": 0},
            {"id": 12, "title": "Weekly", "created_at": "2026-12-01 10:00:00", "completed_at": null,
             "priority": 1, "due_date": "2026-12-09", "project_id": 50, "repeat": "weekly", "repeat_day": 9,
             "repeat_of": null, "repeat_until": null, "seasonal": 1}
        ],
        "task_steps": [{"id": 1, "task_id": 12, "text": "Kitchen", "done": 1}],
        "notes": [{"id": 77, "title": "Plans", "body": "x", "content": null, "color": "blue", "project_id": null,
                   "task_id": 12, "created_at": "2026-12-01 10:00:00", "updated_at": "2026-12-02 10:00:00"}],
        "task_types": [{"id": 3, "name": "Meetings", "position": 0, "hidden": 0}],
        "pay_cycles": [{"id": 30, "start_date": "2026-11-24", "end_date": "2026-12-08", "rate_cents": 1500,
                        "local_rate": 56.25, "date_paid": null}],
        "time_entries": [{"id": 1, "cycle_id": 30, "date": "2026-12-01", "task_type": "Meetings", "minutes": 90, "notes": ""}],
        "invoice_lines": [{"cycle_id": 30, "task_type": "Meetings", "received_cents": 2250}],
        "rate_changes": [{"id": 1, "effective_date": "2026-11-24", "rate_cents": 1500, "local_rate": null, "notes": ""}],
        "pay_issues": [{"id": 1, "cycle_id": 30, "date_noticed": "2026-12-03", "issue_type": "Late", "amount_cents": null,
                        "status": "Open", "resolution_notes": ""}],
        "settings": [{"key": "hours_local_name", "value": "PHP"}, {"key": "backup_extra_folder", "value": "C:\\x"}]
    }';
    answer jsonb;
    weekly bigint;
    broken jsonb;
begin
    answer := public.import_everything(data);
    select id into weekly from public.tasks where title = 'Weekly';
    if (select repeat_of from public.tasks where title = 'Copy') <> weekly then raise exception 'FAIL: copy link'; end if;
    if (select p.name from public.tasks t join public.projects p on p.id = t.project_id where t.id = weekly) <> 'Website' then
        raise exception 'FAIL: project link';
    end if;
    if not (select seasonal from public.tasks where id = weekly) then raise exception 'FAIL: seasonal'; end if;
    if (select completed_at from public.tasks where title = 'Copy') <> '2026-12-02 15:00:00+00' then raise exception 'FAIL: time'; end if;
    if (select task_id from public.task_steps) <> weekly or not (select done from public.task_steps) then raise exception 'FAIL: step'; end if;
    if (select task_id from public.notes) <> weekly or (answer -> 'notes' ->> '77')::bigint <> (select id from public.notes) then
        raise exception 'FAIL: note %', answer;
    end if;
    if (select string_agg(name, ',') from public.task_types) <> 'Meetings' then raise exception 'FAIL: task types'; end if;
    if (select count(*) from public.pay_cycles) <> 1
        or (select local_rate from public.pay_cycles) <> 56.25
        or (select cycle_id from public.time_entries) <> (select id from public.pay_cycles)
        or (select cycle_id from public.invoice_lines) <> (select id from public.pay_cycles)
        or (select cycle_id from public.pay_issues) <> (select id from public.pay_cycles) then
        raise exception 'FAIL: hours links';
    end if;
    if (select string_agg(key, ',') from public.settings) <> 'hours_local_name' then raise exception 'FAIL: settings'; end if;
    if (select name from public.profiles) <> 'Red' then raise exception 'FAIL: name'; end if;
    begin
        perform public.import_everything(data);
        raise exception 'FAIL: moved twice';
    exception when raise_exception then
        if sqlerrm <> 'Your account already has data, so nothing was moved.' then raise; end if;
    end;

    -- A move that fails partway leaves nothing behind.
    delete from public.tasks; delete from public.projects; delete from public.notes;
    delete from public.pay_cycles; delete from public.rate_changes; delete from public.task_types;
    delete from public.pay_issues;
    broken := jsonb_set(data, '{time_entries,0,minutes}', '"lots"');
    begin
        perform public.import_everything(broken);
        raise exception 'FAIL: broken data moved';
    exception when invalid_text_representation then null;
    end;
    if exists (select 1 from public.tasks) or exists (select 1 from public.projects) then
        raise exception 'FAIL: half a move was kept';
    end if;
end $$;

select 'ALL MOVE CHECKS PASSED' as result;
rollback;
