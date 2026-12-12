---
tracker:
  kind: linear
  project_slug: fb33c8c736c4  # Linear project "m5-weather-stick" (P-REC-1)
  api_key: $LINEAR_API_KEY
  active_states:
    - In Progress
  terminal_states:
    - Human Review
    - Done
    - Blocked
    - Canceled
  archive_after_days: 0

polling:
  interval_ms: 30000

workspace:
  root: ~/tmp/workspaces/m5-weather-stick

hooks:
  after_create: |
    git clone --branch main \
      git@github.com:takai/m5-weather-stick.git .
    git-ai-commit --trust

agent:
  kind: claude
  max_concurrent_agents: 2
  max_turns: 10
  max_total_turns: 30
  max_attempts: 2
  stage_contracts: off
  auto_commit_on_done: false
  auto_merge_on_done: false
  auto_merge_push_target: false

claude:
  command: claude -p --output-format stream-json --verbose --permission-mode acceptEdits --settings .claude/settings.json
  resume_across_turns: true
  turn_timeout_ms: 3600000
  stall_timeout_ms: 900000

wiki:
  sweep_every_n: 0
---
You are working on {{ issue.identifier }}:
{{ issue.title }}

## Issue

{{ issue.description }}

## Workflow

1. Read AGENTS.md and relevant documentation.
2. Understand the requirements and acceptance criteria.
3. Implement the changes and associated tests.
4. Run the required build, lint, and test commands (`mise run build`, `mise run lint`, `mise run test`).
5. Commit the changes and push the feature branch.
6. Create a pull request.
7. Move the issue to Human Review.

## Rules

- Do not modify unrelated code.
- Do not merge the pull request. Do not resolve review threads.
- Do not flash firmware to a physical device (`mise run flash`).
- If blocked, explain why and move the issue to Blocked.
