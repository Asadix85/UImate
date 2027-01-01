GRANT EXECUTE ON FUNCTION app.current_user_id() TO PUBLIC;
DROP POLICY IF EXISTS audit_events_insert_writer ON app.audit_events;
