//! Organization membership (HB-ACCESS-011).

use serde::{Deserialize, Serialize};

/// The role a user holds in one organization. The role names the member's standing; access to
/// content comes only from grants through the permission model ([`crate::permission`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrgRole {
    /// Owns the organization.
    Owner,
    /// Administers the organization: members, groups, projects and configuration.
    Administrator,
    /// Works in the projects the organization grants access to.
    Member,
    /// Sees only the projects they are invited to (HB-ACCESS-015).
    Guest,
}

impl OrgRole {
    /// Every role, in declaration order.
    pub const ALL: [Self; 4] = [Self::Owner, Self::Administrator, Self::Member, Self::Guest];

    /// The stable lowercase name used in protocols and the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Administrator => "administrator",
            Self::Member => "member",
            Self::Guest => "guest",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_names_are_stable_lowercase() {
        assert_eq!(OrgRole::ALL.len(), 4);
        assert_eq!(
            OrgRole::ALL.map(OrgRole::as_str),
            ["owner", "administrator", "member", "guest"]
        );
    }
}
