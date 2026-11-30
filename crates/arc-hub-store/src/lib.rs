//! Persistence of Arc Hub: PostgreSQL repositories and embedded migrations, the transactional
//! outbox, the job queue tables and the blob store over filesystem and S3-compatible backends.
//!
//! Skeleton: the store lands with the operations baseline (issue #2). Repository functions will
//! take the organization context as a required argument and compile the permission evaluator's
//! rules into SQL predicates, so that every organization-scoped query is constrained by `org_id`
//! and every list is filtered in the database.

pub mod repositories;
