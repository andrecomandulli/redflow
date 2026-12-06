-- Phase 2d: moving a computer's Redflow file into the signed-in person's account, once.
--
-- The app sends everything in one go; it all goes in, or nothing does. Rows get new ids,
-- and links between them (tasks to projects, hours to pay cycles and so on) follow.
-- It refuses when the account already holds data, so nothing can be copied twice.

-- "YYYY-MM-DD HH:MM:SS" in UTC, as the local file keeps times, or null.
create function private.from_stamp(at text) returns timestamptz
language sql immutable set search_path = ''
as $$ select case when at is null then null else (at || '+00')::timestamptz end $$;
grant execute on function private.from_stamp(text) to authenticated;

-- Returns {"notes": {"old id": new id, ...}}, so the app can carry sticky windows over.
create function public.import_everything(p_data jsonb) returns jsonb
language plpgsql set search_path = ''
as $$
declare
    r jsonb;
    v_new bigint;
    m_projects jsonb := '{}';
    m_tasks jsonb := '{}';
    m_notes jsonb := '{}';
    m_cycles jsonb := '{}';
    v_name text;
begin
    if not (select private.is_member()) then
        raise exception 'Join Redflow first.';
    end if;
    -- Empty pay cycles and the starting task types come with every account; anything else is data.
    if exists (select 1 from public.tasks) or exists (select 1 from public.projects)
        or exists (select 1 from public.notes) or exists (select 1 from public.time_entries)
        or exists (select 1 from public.invoice_lines) or exists (select 1 from public.rate_changes)
        or exists (select 1 from public.pay_issues)
        or exists (select 1 from public.pay_cycles
                   where rate_cents is not null or local_rate is not null or date_paid is not null) then
        raise exception 'Your account already has data, so nothing was moved.';
    end if;
    delete from public.pay_cycles;
    delete from public.task_types;

    for r in select * from jsonb_array_elements(coalesce(p_data -> 'projects', '[]')) loop
        insert into public.projects (name, created_at, archived_at)
        values (r ->> 'name', coalesce(private.from_stamp(r ->> 'created_at'), now()),
                private.from_stamp(r ->> 'archived_at'))
        returning id into v_new;
        m_projects := m_projects || jsonb_build_object(r ->> 'id', v_new);
    end loop;

    for r in select * from jsonb_array_elements(coalesce(p_data -> 'tasks', '[]')) loop
        insert into public.tasks (title, created_at, completed_at, priority, due_date, project_id,
                                  repeat, repeat_day, repeat_until, seasonal)
        values (r ->> 'title', coalesce(private.from_stamp(r ->> 'created_at'), now()),
                private.from_stamp(r ->> 'completed_at'), (r ->> 'priority')::smallint,
                (r ->> 'due_date')::date, (m_projects ->> (r ->> 'project_id'))::bigint,
                r ->> 'repeat', (r ->> 'repeat_day')::smallint, (r ->> 'repeat_until')::date,
                coalesce((r ->> 'seasonal')::boolean, false))
        returning id into v_new;
        m_tasks := m_tasks || jsonb_build_object(r ->> 'id', v_new);
    end loop;
    -- Finished copies point at the task they repeat, which may come later in the list.
    for r in select * from jsonb_array_elements(coalesce(p_data -> 'tasks', '[]')) loop
        if r ->> 'repeat_of' is not null then
            update public.tasks set repeat_of = (m_tasks ->> (r ->> 'repeat_of'))::bigint
            where id = (m_tasks ->> (r ->> 'id'))::bigint;
        end if;
    end loop;

    insert into public.task_steps (task_id, text, done)
    select (m_tasks ->> (s ->> 'task_id'))::bigint, s ->> 'text', (s ->> 'done')::boolean
    from jsonb_array_elements(coalesce(p_data -> 'task_steps', '[]')) s
    where m_tasks ? (s ->> 'task_id');

    for r in select * from jsonb_array_elements(coalesce(p_data -> 'notes', '[]')) loop
        insert into public.notes (title, body, content, color, project_id, task_id, created_at, updated_at)
        values (r ->> 'title', r ->> 'body', r ->> 'content', r ->> 'color',
                (m_projects ->> (r ->> 'project_id'))::bigint, (m_tasks ->> (r ->> 'task_id'))::bigint,
                coalesce(private.from_stamp(r ->> 'created_at'), now()),
                coalesce(private.from_stamp(r ->> 'updated_at'), now()))
        returning id into v_new;
        m_notes := m_notes || jsonb_build_object(r ->> 'id', v_new);
    end loop;

    insert into public.task_types (name, position, hidden)
    select t ->> 'name', (t ->> 'position')::integer, (t ->> 'hidden')::boolean
    from jsonb_array_elements(coalesce(p_data -> 'task_types', '[]')) t;

    for r in select * from jsonb_array_elements(coalesce(p_data -> 'pay_cycles', '[]')) loop
        insert into public.pay_cycles (start_date, end_date, rate_cents, local_rate, date_paid)
        values ((r ->> 'start_date')::date, (r ->> 'end_date')::date, (r ->> 'rate_cents')::integer,
                (r ->> 'local_rate')::double precision, (r ->> 'date_paid')::date)
        returning id into v_new;
        m_cycles := m_cycles || jsonb_build_object(r ->> 'id', v_new);
    end loop;

    insert into public.time_entries (cycle_id, date, task_type, minutes, notes)
    select (m_cycles ->> (e ->> 'cycle_id'))::bigint, (e ->> 'date')::date, e ->> 'task_type',
           (e ->> 'minutes')::integer, coalesce(e ->> 'notes', '')
    from jsonb_array_elements(coalesce(p_data -> 'time_entries', '[]')) e;

    insert into public.invoice_lines (cycle_id, task_type, received_cents)
    select (m_cycles ->> (l ->> 'cycle_id'))::bigint, l ->> 'task_type', (l ->> 'received_cents')::integer
    from jsonb_array_elements(coalesce(p_data -> 'invoice_lines', '[]')) l;

    insert into public.rate_changes (effective_date, rate_cents, local_rate, notes)
    select (c ->> 'effective_date')::date, (c ->> 'rate_cents')::integer,
           (c ->> 'local_rate')::double precision, coalesce(c ->> 'notes', '')
    from jsonb_array_elements(coalesce(p_data -> 'rate_changes', '[]')) c;

    insert into public.pay_issues (cycle_id, date_noticed, issue_type, amount_cents, status, resolution_notes)
    select (m_cycles ->> (i ->> 'cycle_id'))::bigint, (i ->> 'date_noticed')::date, i ->> 'issue_type',
           (i ->> 'amount_cents')::integer, i ->> 'status', coalesce(i ->> 'resolution_notes', '')
    from jsonb_array_elements(coalesce(p_data -> 'pay_issues', '[]')) i;

    -- Only choices that follow the person; the app leaves out the ones that belong to one computer.
    insert into public.settings (key, value)
    select s ->> 'key', s ->> 'value'
    from jsonb_array_elements(coalesce(p_data -> 'settings', '[]')) s
    where s ->> 'key' in ('off_season', 'hours_weekly_target_minutes', 'hours_local_name',
                          'hours_fx_from', 'hours_fx_to', 'hours_timer', 'hours_timer_last_type')
    on conflict (user_id, key) do update set value = excluded.value;

    v_name := left(trim(coalesce(p_data ->> 'name', '')), 40);
    if v_name <> '' then
        update public.profiles set name = v_name where user_id = (select auth.uid());
    end if;

    return jsonb_build_object('notes', m_notes);
end;
$$;

revoke all on function public.import_everything(jsonb) from public, anon;
grant execute on function public.import_everything(jsonb) to authenticated;
