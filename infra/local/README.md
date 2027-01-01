# Local development services

This Compose file is for local development only. It binds PostgreSQL to loopback and uses a named local volume. It is not a production deployment definition.

1. Copy the repository root `.env.example` to `.env`.
2. Replace the local placeholder password with a long random value.
3. Start PostgreSQL from the repository root:

   ```sh
   docker compose --env-file .env -f infra/local/compose.yaml up -d
   ```

4. Confirm the container is healthy:

   ```sh
   docker compose --env-file .env -f infra/local/compose.yaml ps
   ```

5. Stop the service without deleting local data:

   ```sh
   docker compose --env-file .env -f infra/local/compose.yaml down
   ```

To intentionally delete the local database volume, use `down --volumes`. This is destructive and must never be run against production infrastructure.
