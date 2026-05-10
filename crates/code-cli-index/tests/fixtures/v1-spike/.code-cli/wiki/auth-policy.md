---
type: policy
tags: [auth, session]
priority: high
related: [src::auth::login, src::auth::AuthService]
---

# Auth Policy

This policy governs authentication and session management.
All login operations must use `fn login` from the auth module.
The `AuthService` trait defines the contract for authentication providers.
