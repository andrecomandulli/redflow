-- Phase 2e: restoring a backup into the signed-in person's account.
--
-- Everything the person has online is cleared and the backup's contents go in, through the
-- same step that moves a computer's file (import_everything). It all happens in one go: if
-- any part fails, nothing changes. A running shift timer is left as it is.

create function public.restore_everything(p_data jsonb) returns jsonb
language plpgsql set search_path = ''
as $$
declare
    v_me uuid := (select auth.uid());
begin
    if not (select private.is_member()) then
        raise exception 'Join Redflow first.';
    end if;
    -- Supabase refuses a delete without a WHERE from the app, so each says whose rows.
    delete from public.invoice_lines where user_id = v_me;
    delete from public.pay_issues where user_id = v_me;
    delete from public.time_entries where user_id = v_me;
    delete from public.rate_changes where user_id = v_me;
    delete from public.task_steps where user_id = v_me;
    delete from public.notes where user_id = v_me;
    update public.tasks set repeat_of = null where user_id = v_me and repeat_of is not null;
    delete from public.tasks where user_id = v_me;
    delete from public.projects where user_id = v_me;
    delete from public.pay_cycles where user_id = v_me;
    delete from public.task_types where user_id = v_me;
    delete from public.settings where user_id = v_me and key <> 'hours_timer';

    return public.import_everything(jsonb_set(p_data, '{settings}', coalesce(
        (select jsonb_agg(s) from jsonb_array_elements(coalesce(p_data -> 'settings', '[]')) s
         where s ->> 'key' <> 'hours_timer'),
        '[]')));
end;
$$;

revoke all on function public.restore_everything(jsonb) from public, anon;
grant execute on function public.restore_everything(jsonb) to authenticated;
