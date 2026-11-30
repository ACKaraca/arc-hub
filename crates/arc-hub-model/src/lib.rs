//! The domain kernel of Arc Hub: tenancy identifiers, organization roles, the permission
//! evaluator and token scopes.
//!
//! The crate is pure data and pure functions: no I/O, no clock, no randomness. The store loads
//! the rows and expands the principal's groups, company and roles; the evaluator answers every
//! permission check with its explanation ([`permission`]); the remaining kernel areas — accounts
//! and membership, properties, records and workflows, events — are added as their slices land.
//!
//! No function in this crate panics.

pub mod id;
pub mod permission;
pub mod tenancy;
pub mod token;

pub use id::{
    CompanyId, ContainerStateId, FolderId, GroupId, LifecycleStateId, ModuleId, OrgId, ProjectId,
    RecordTypeId, RoleId, ServiceAccountId, UserId,
};
pub use permission::{
    Explanation, FolderNode, Grant, Level, OrderedLevel, Principal, RecordGrant, RecordRight,
    Scope, StateCap, StateRef, Target, evaluate,
};
pub use tenancy::OrgRole;
pub use token::{ScopeToken, TokenScopes, permits_api_call};
