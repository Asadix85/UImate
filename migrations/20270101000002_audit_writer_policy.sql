-- Dedicated audit/security writer paths.
-- INSERT is permitted by RLS only as a policy gate; database GRANTs restrict it
-- to the isolated audit-writer and security-operator roles.
CREATE POLICY audit_events_insert_writer ON app.audit_events
    FOR INSERT WITH CHECK (true);
REVOKE ALL ON FUNCTION app.current_user_id() FROM PUBLIC;
