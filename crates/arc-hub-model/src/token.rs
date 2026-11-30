//! Token scopes of the API (ADR-0004): a token never extends the principal's permissions; the
//! effective permission of an API call is the intersection of the token's scopes with the
//! permission evaluator's answer.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::permission::{Explanation, OrderedLevel};

/// One scope token as a token presents it, for example `documents:read`: lowercase module name,
/// colon, lowercase action.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ScopeToken(String);

impl ScopeToken {
    /// Accepts one non-empty token of lowercase ASCII letters, digits, colons and hyphens, and
    /// refuses everything else; tokens reach the server through clients, so nothing else is
    /// accepted.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        if text.is_empty()
            || !text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ':' || c == '-')
        {
            return None;
        }
        Some(Self(text.to_owned()))
    }
}

impl fmt::Display for ScopeToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The scopes an access token presents. The set is compared by exact membership: one token never
/// implies another.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TokenScopes(BTreeSet<ScopeToken>);

impl TokenScopes {
    /// The empty set: the token may act on nothing.
    #[must_use]
    pub const fn empty() -> Self {
        Self(BTreeSet::new())
    }

    /// Adds one scope token.
    pub fn insert(&mut self, token: ScopeToken) {
        self.0.insert(token);
    }

    /// Whether the token carries `required`.
    #[must_use]
    pub fn permits(&self, required: &ScopeToken) -> bool {
        self.0.contains(required)
    }
}

/// Whether an API call may proceed (ADR-0004): the evaluator's answer must reach `required` and
/// the token must carry `required_scope`. A token scope never adds what permissions deny.
#[must_use]
pub fn permits_api_call(
    explanation: &Explanation,
    required: OrderedLevel,
    scopes: &TokenScopes,
    required_scope: &ScopeToken,
) -> bool {
    explanation.permits(required) && scopes.permits(required_scope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission::OrderedLevel;

    fn scopes_of(text: &[&str]) -> TokenScopes {
        let mut scopes = TokenScopes::empty();
        for token in text {
            scopes.insert(ScopeToken::new(token).unwrap());
        }
        scopes
    }

    #[test]
    fn tokens_accept_lowercase_names_colons_and_hyphens_only() {
        assert!(ScopeToken::new("documents:read").is_some());
        assert!(ScopeToken::new("records:write-all").is_some());
        for refused in [
            "",
            "Documents:Read",
            "documents read",
            "documents:réad",
            "doc\n",
        ] {
            assert!(ScopeToken::new(refused).is_none(), "{refused:?}");
        }
    }

    #[test]
    fn scope_membership_is_exact() {
        let scopes = scopes_of(&["documents:read", "documents:write"]);
        assert!(scopes.permits(&ScopeToken::new("documents:read").unwrap()));
        assert!(!scopes.permits(&ScopeToken::new("documents:download").unwrap()));
        assert!(!TokenScopes::empty().permits(&ScopeToken::new("documents:read").unwrap()));
    }

    #[test]
    fn every_cell_of_the_permission_scope_matrix() {
        let read = ScopeToken::new("documents:read").unwrap();
        for level in OrderedLevel::ALL {
            for present in [false, true] {
                let explanation = Explanation {
                    level: present.then_some(level),
                    submit: false,
                    from_grant: present.then_some(0),
                    capped_by: None,
                };
                for token in [false, true] {
                    let scopes = if token {
                        scopes_of(&["documents:read"])
                    } else {
                        TokenScopes::empty()
                    };
                    for required in OrderedLevel::ALL {
                        assert_eq!(
                            permits_api_call(&explanation, required, &scopes, &read),
                            present && level >= required && token,
                            "level {level:?} present {present} token {token} required {required:?}"
                        );
                    }
                }
            }
        }
    }
}
