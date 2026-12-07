-- Checks the online templates (supabase/migrations/20261211000001_templates.sql). Run in the
-- TEST project only. Plays two made-up people; stops with "FAIL: ..." at the first difference;
-- everything is rolled back.

begin;

insert into auth.users (id, email) values
    ('00000000-0000-0000-0000-00000000000a', 'a@example.invalid'),
    ('00000000-0000-0000-0000-00000000000b', 'b@example.invalid');
insert into public.profiles (user_id, name) values
    ('00000000-0000-0000-0000-00000000000a', 'A'), ('00000000-0000-0000-0000-00000000000b', 'B');
set local role authenticated;
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","role":"authenticated"}', true);

-- Groups and templates: the rules on keywords and names, the change time, and a deleted group.
do $$
declare g bigint; t bigint; was timestamptz; got text;
begin
    insert into public.template_groups (name) values ('Emails') returning id into g;
    begin
        insert into public.template_groups (name) values ('emails');
        raise exception 'FAIL: two groups with one name';
    exception when unique_violation then null;
    end;
    insert into public.templates (group_id, keyword, name, body, html)
    values (g, '/sig', 'Signature', 'Best regards', '<p><strong>Best</strong> regards</p>') returning id into t;
    begin
        insert into public.templates (keyword, body) values ('/SIG', 'x');
        raise exception 'FAIL: keyword taken twice, whatever the case';
    exception when unique_violation then null;
    end;
    begin
        insert into public.templates (keyword, body) values ('two words', 'x');
        raise exception 'FAIL: keyword with a space';
    exception when check_violation then null;
    end;
    begin
        insert into public.templates (keyword, body) values ('', 'x');
        raise exception 'FAIL: empty keyword';
    exception when check_violation then null;
    end;
    update public.templates set created_at = '2020-01-01', updated_at = '2020-01-01' where id = t;
    update public.templates set loose = true where id = t;
    if (select updated_at from public.templates where id = t) < now() - interval '1 minute' then
        raise exception 'FAIL: change time not updated';
    end if;

    select r ->> 'keyword' || '|' || (r ->> 'group_id') || '|' || (r ->> 'loose') || '|' || (r ->> 'created_at')
    into got from jsonb_array_elements(public.snapshot(array['templates']) -> 'templates') r;
    if got <> '/sig|' || g || '|true|2020-01-01 00:00:00' then raise exception 'FAIL: snapshot gave %', got; end if;
    if jsonb_array_length(public.snapshot(array['template_groups']) -> 'template_groups') <> 1 then
        raise exception 'FAIL: snapshot of groups';
    end if;

    delete from public.template_groups where id = g;
    if (select group_id from public.templates where id = t) is not null then
        raise exception 'FAIL: template kept a deleted group';
    end if;
end $$;

-- Importing: new keywords added, taken ones kept or replaced, into the chosen group.
do $$
declare g bigint; got jsonb; rows jsonb := '[
    {"keyword": "/sig", "name": "New signature", "body": "Cheers", "html": null},
    {"keyword": "/addr", "name": "", "body": "12 Main St", "loose": false, "enabled": true},
    {"keyword": "/ty", "name": "Thanks", "body": "Thank you!"}]';
begin
    insert into public.template_groups (name) values ('Imported') returning id into g;
    got := public.templates_import(rows, g, false);
    if got <> '{"added": 2, "kept": 1, "replaced": 0}' then raise exception 'FAIL: import gave %', got; end if;
    if (select body from public.templates where keyword = '/sig') <> 'Best regards' then
        raise exception 'FAIL: kept template changed';
    end if;
    got := public.templates_import(rows, null, true);
    if got <> '{"added": 0, "kept": 0, "replaced": 3}' then raise exception 'FAIL: replace gave %', got; end if;
    if (select body || '|' || coalesce(html, 'none') || '|' || coalesce(group_id::text, 'none')
        from public.templates where keyword = '/sig') <> 'Cheers|none|none' then
        raise exception 'FAIL: replaced template';
    end if;
    begin
        perform public.templates_import(rows, 999999, false);
        raise exception 'FAIL: imported into a missing group';
    exception when raise_exception then
        if sqlerrm like 'FAIL%' then raise; end if;
    end;
end $$;

-- Restoring a backup replaces the templates and their groups, links kept.
do $$
declare got text;
begin
    perform public.restore_everything('{
        "name": "A",
        "template_groups": [{"id": 4, "name": "Work", "position": 0}],
        "templates": [
            {"id": 9, "group_id": 4, "keyword": "/mtg", "name": "Meeting", "body": "Can we meet?",
             "html": "<p>Can we <em>meet</em>?</p>", "loose": 1, "enabled": 0,
             "created_at": "2026-12-01 10:00:00", "updated_at": "2026-12-02 10:00:00"},
            {"id": 10, "group_id": null, "keyword": "/x", "body": "x"}]}');
    select string_agg(t.keyword || ':' || coalesce(g.name, '-') || ':' || t.loose || ':' || t.enabled, ',' order by t.keyword)
    into got from public.templates t left join public.template_groups g on g.id = t.group_id;
    if got <> '/mtg:Work:true:false,/x:-:false:true' then raise exception 'FAIL: restored %', got; end if;
end $$;

-- B sees and changes none of A's templates or groups.
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000b","role":"authenticated"}', true);
do $$
declare n integer;
begin
    if exists (select 1 from public.templates) or exists (select 1 from public.template_groups) then
        raise exception 'FAIL: B sees A''s templates';
    end if;
    if jsonb_array_length(public.snapshot(array['templates']) -> 'templates') <> 0 then
        raise exception 'FAIL: B''s snapshot has A''s templates';
    end if;
    update public.templates set body = 'hacked' where keyword = '/mtg';
    delete from public.templates where keyword = '/x';
    get diagnostics n = row_count;
    if n <> 0 then raise exception 'FAIL: B deleted a template'; end if;
    -- B may use the same keyword as A: keywords are one of each per person.
    insert into public.templates (keyword, body) values ('/mtg', 'B''s own');
    begin
        insert into public.templates (user_id, keyword, body)
        values ('00000000-0000-0000-0000-00000000000a', '/b', 'planted');
        raise exception 'FAIL: B added a template for A';
    exception when insufficient_privilege then null;
    end;
end $$;
reset role;
do $$ begin
    if (select body from public.templates
        where user_id = '00000000-0000-0000-0000-00000000000a' and keyword = '/mtg') <> 'Can we meet?'
        or not exists (select 1 from public.templates
                       where user_id = '00000000-0000-0000-0000-00000000000a' and keyword = '/x') then
        raise exception 'FAIL: B changed A''s templates';
    end if;
end $$;

select 'ALL TEMPLATE CHECKS PASSED' as result;
rollback;
