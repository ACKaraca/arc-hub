//! Typed identifiers of the Arc Hub domain (HB-ACCESS-011 to HB-ACCESS-014).
//!
//! Every object of the server carries a 128-bit identifier of the suite foundation `arc-base`
//! (version 7 layout, so identifiers sort by creation time), wrapped in a distinct type per
//! kind: an identifier of one kind becomes a value of another only through the explicit
//! `as_u128` and `from_u128` of [`arc_base::Identifier`]. The identifiers themselves come from
//! [`arc_base::IdGenerator`]; the server generates them and the store persists them.

use std::fmt;
use std::str::FromStr;

use arc_base::error::codes;
use arc_base::id::Identifier;
use arc_base::{Error, Result};
use serde::{Deserialize, Serialize};

/// Parses the text form of an identifier: only the hyphenated (36) and plain (32) forms;
/// braces and URN prefixes are rejected with `base.id.invalid`.
fn parse(text: &str) -> Result<uuid::Uuid> {
    if !matches!(text.len(), 32 | 36) {
        return Err(Error::new(codes::ID_INVALID));
    }
    uuid::Uuid::try_parse(text).map_err(|cause| Error::new(codes::ID_INVALID).with_source(cause))
}

macro_rules! hub_identifier {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        ///
        /// The text form is the lowercase hyphenated form; parsing accepts upper- or lowercase,
        /// hyphenated or not, and rejects everything else with `base.id.invalid`. Ordering
        /// follows the raw value, so identifiers sort by generation time.
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(uuid::Uuid);

        impl Identifier for $name {
            fn from_u128(raw: u128) -> Self {
                Self(uuid::Uuid::from_u128(raw))
            }

            fn as_u128(self) -> u128 {
                self.0.as_u128()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self.0.as_hyphenated(), f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), self)
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(text: &str) -> Result<Self> {
                parse(text).map(Self)
            }
        }
    };
}

hub_identifier!(
    /// Identifies an organization: the tenancy boundary of the server.
    OrgId
);
hub_identifier!(
    /// Identifies a project of one organization.
    ProjectId
);
hub_identifier!(
    /// Identifies a company listed in one organization.
    CompanyId
);
hub_identifier!(
    /// Identifies a user account; accounts are server-level.
    UserId
);
hub_identifier!(
    /// Identifies an organization group.
    GroupId
);
hub_identifier!(
    /// Identifies a project role.
    RoleId
);
hub_identifier!(
    /// Identifies a service account: a principal like a user.
    ServiceAccountId
);
hub_identifier!(
    /// Identifies a folder of one project.
    FolderId
);
hub_identifier!(
    /// Identifies a module configuration of one project: one module of the server enabled there.
    ModuleId
);
hub_identifier!(
    /// Identifies a record type of one project.
    RecordTypeId
);
hub_identifier!(
    /// Identifies a container state definition of one project.
    ContainerStateId
);
hub_identifier!(
    /// Identifies a lifecycle state definition.
    LifecycleStateId
);

#[cfg(test)]
mod tests {
    use super::*;
    use arc_base::IdGenerator;
    use arc_base::id::Identifier;

    #[test]
    fn text_form_round_trips_through_the_parser() {
        for raw in [0, 1, u128::MAX / 2, u128::MAX] {
            let id = OrgId::from_u128(raw);
            let parsed: OrgId = id.to_string().parse().unwrap();
            assert_eq!(parsed, id);
            assert_eq!(parsed.as_u128(), raw);
            let upper = ProjectId::from_u128(raw).to_string().to_uppercase();
            assert_eq!(upper.parse::<ProjectId>().unwrap().as_u128(), raw);
        }
        for text in [
            "016f5e66-e800-7254-a8ef-e333b266f103",
            "016f5e66e8007254a8efe333b266f103",
        ] {
            assert_eq!(
                FolderId::from_str(text).unwrap().to_string(),
                "016f5e66-e800-7254-a8ef-e333b266f103"
            );
        }
    }

    #[test]
    fn generated_identifiers_are_version_7_and_increasing() {
        let mut generator = IdGenerator::seeded(3);
        let ids: Vec<OrgId> = (0..4).map(|_| generator.generate()).collect();
        for id in &ids {
            let uuid = uuid::Uuid::from_u128(id.as_u128());
            assert_eq!(uuid.get_version_num(), 7);
            assert_eq!(uuid.get_variant(), uuid::Variant::RFC4122);
        }
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn rejected_texts_carry_the_invalid_code() {
        for text in [
            "",
            "not-an-identifier",
            "{016f5e66-e800-7254-a8ef-e333b266f103}",
            "urn:uuid:016f5e66-e800-7254-a8ef-e333b266f103",
            "016f5e66-e800-7254-a8ef-e333b266f10",
        ] {
            let error = text.parse::<OrgId>().unwrap_err();
            assert_eq!(error.code(), codes::ID_INVALID.code);
        }
    }

    #[test]
    fn debug_names_the_type() {
        let id = OrgId::from_u128(0);
        assert!(format!("{id:?}").starts_with("OrgId("));
    }
}
