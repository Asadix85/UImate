# Identity and tenant ER diagram

```mermaid
erDiagram
    USERS ||--|| USER_PROFILES : has
    USERS ||--o{ EXTERNAL_IDENTITIES : links
    USERS ||--o{ USER_SESSIONS : owns
    USERS ||--o{ ACCOUNT_LINK_CHALLENGES : starts
    USERS ||--o{ ROLE_ASSIGNMENTS : receives
    USERS ||--o{ ROLE_ASSIGNMENTS : grants
    USERS ||--o{ AUDIT_EVENTS : acts

    USERS {
        uuid id PK
        text status
        timestamptz created_at
        timestamptz updated_at
    }
    USER_PROFILES {
        uuid user_id PK,FK
        text display_name
        text locale
        text timezone
        timestamptz updated_at
    }
    EXTERNAL_IDENTITIES {
        uuid id PK
        uuid user_id FK
        text provider
        text provider_subject
        timestamptz verified_at
    }
    USER_SESSIONS {
        uuid id PK
        uuid user_id FK
        bytea token_hash UK
        timestamptz expires_at
        timestamptz revoked_at
        uuid rotated_from_session_id FK
    }
    ACCOUNT_LINK_CHALLENGES {
        uuid id PK
        uuid user_id FK
        text provider
        bytea challenge_hash
        timestamptz expires_at
        timestamptz consumed_at
    }
    ROLE_ASSIGNMENTS {
        uuid id PK
        uuid user_id FK
        text role_key
        uuid granted_by_user_id FK
        timestamptz granted_at
        timestamptz revoked_at
    }
    AUDIT_EVENTS {
        uuid id PK
        uuid actor_user_id FK
        text action
        text target_type
        text target_id
        text outcome
        uuid request_id
        jsonb metadata
        timestamptz created_at
    }
```

This diagram shows relational ownership only. PostgreSQL RLS policies and database grants define which rows and operations the runtime role can actually access.
