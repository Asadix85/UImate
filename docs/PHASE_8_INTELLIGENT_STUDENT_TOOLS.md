# Phase 8 — Intelligent student tools

Date: 2027-01-01
Status: **Planning only — blocked on Phase 7 exit**
Branch baseline: follows `phase-7/launch-hardening`

## Goal

Add genuinely useful AI-assisted capabilities only after UImate's identity, academic data quality, authorization, retention and operational controls are proven. AI is an assistive layer; it must never become a second source of truth or silently mutate academic records.

## Candidate capabilities

1. **Grounded daily brief:** summarize upcoming deadlines, announcements and calendar events with links to the exact source records and clear freshness timestamps.
2. **Semantic academic search:** search the user's own courses, announcements, assignments and saved resources with strict user/tenant filtering.
3. **Study planning suggestions:** propose a schedule from user-selected tasks and available time; user reviews and confirms every change.
4. **Announcement/content summaries:** concise summaries with source citations, timestamps and an explicit indication when the source is stale or incomplete.
5. **Natural-language navigation:** translate user intent into safe read-only filters and navigation actions; never infer permission from the prompt.

## Non-negotiable design

- AI requests are scoped to the authenticated user's authorized records before retrieval.
- Retrieval and tool execution enforce authorization server-side; prompt text is never an authorization boundary.
- Every factual summary links to source records and identifies missing/uncertain information.
- No silent creation, completion, deletion, rescheduling or account changes.
- Opt-in controls, per-feature disable switches, clear data-use disclosures and a non-AI fallback.
- Do not send LMS credentials, session tokens, raw Telegram initData or unnecessary personal data to model providers.
- Define retention and deletion for prompts, retrieved context, outputs and feedback.
- Protect against prompt injection in course content/announcements; retrieved content is untrusted data, not instructions.
- Establish provider/model abstraction, cost ceilings, timeout/retry budgets and safe degraded behavior.
- No training on private student data by default; provider terms and data residency must be reviewed before selection.

## Delivery sequence

1. Establish quality baselines for academic projections and source provenance.
2. Define evaluation datasets from synthetic/sanitized records and task-specific success metrics.
3. Implement grounded daily brief as the first narrow vertical slice.
4. Add semantic search only if PostgreSQL full-text search is insufficient in measured evaluations.
5. Add planning suggestions with explicit confirmation and conflict detection.
6. Run privacy, prompt-injection, authorization and hallucination evaluations.
7. Offer opt-in pilot behind a feature flag after Phase 7 has passed.

## Exit criteria

- Every factual output has source references and freshness metadata.
- Authorization tests prove cross-user retrieval denial.
- Evaluation meets documented quality thresholds on representative synthetic/sanitized tasks.
- Prompt-injection and data-exfiltration tests pass.
- Cost, latency, retention and fallback behavior are measured and documented.
- All state-changing suggestions require explicit user confirmation.
- Users can opt out and delete eligible AI data.
- Product owner approves the pilot.

## Deferred

No model provider, vector database, external AI service, embeddings pipeline or production AI feature is selected/provisioned in this planning document. Prefer PostgreSQL capabilities first; add infrastructure only after evidence.
