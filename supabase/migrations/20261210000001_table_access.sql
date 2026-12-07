-- Table access for signed-in people, said out loud.
--
-- The test project was made when Supabase still gave signed-in people access to every new
-- table by itself; the real project was made after that changed, so without this step the
-- app could reach none of its tables. The rules in the foundations still decide whose rows
-- each person may touch: this only opens the door they check. The profiles table keeps its
-- own narrower access (read, and rename only), and people who aren't signed in get nothing.

do $$
declare t text;
begin
    foreach t in array array[
        'projects', 'tasks', 'task_steps', 'notes', 'task_types', 'pay_cycles',
        'time_entries', 'invoice_lines', 'rate_changes', 'pay_issues', 'settings'
    ] loop
        execute format('grant select, insert, update, delete on public.%I to authenticated', t);
        execute format('grant all on public.%I to service_role', t);
    end loop;
end $$;

grant all on public.profiles to service_role;
-- New rows take their numbers from these.
grant usage, select on all sequences in schema public to authenticated, service_role;
