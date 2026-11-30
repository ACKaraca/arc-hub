//! The permission model of every module ([ADR-0004], HB-ACCESS-017 to HB-ACCESS-021): principals,
//! scopes, grants, state caps, record rights and the pure evaluator that computes an effective
//! level with its explanation. No module evaluates permissions itself; lists and search are
//! filtered by the same rules in SQL, never after fetching.
//!
//! [ADR-0004]: https://github.com/ACKaraca/arc-hub/blob/main/docs/adr/0004-unified-permission-model.md

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::id::{
    CompanyId, ContainerStateId, FolderId, GroupId, LifecycleStateId, ModuleId, OrgId, ProjectId,
    RecordTypeId, RoleId, ServiceAccountId, UserId,
};

/// The ordered levels a folder grants (HB-ACCESS-017). Each level includes everything the levels
/// below it allow; ordering follows the declaration order of the ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderedLevel {
    /// Metadata and the viewer.
    Read,
    /// Original files as well.
    Download,
    /// Markups, issues and comments as well.
    Comment,
    /// New documents and versions as well.
    Upload,
    /// Metadata, rename, move, delete and locks as well.
    Edit,
    /// Permissions, folder settings and subfolders as well.
    Manage,
}

impl OrderedLevel {
    /// Every level, in ladder order from `Read` to `Manage`.
    pub const ALL: [Self; 6] = [
        Self::Read,
        Self::Download,
        Self::Comment,
        Self::Upload,
        Self::Edit,
        Self::Manage,
    ];

    /// The stable lowercase name used in protocols and the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Download => "download",
            Self::Comment => "comment",
            Self::Upload => "upload",
            Self::Edit => "edit",
            Self::Manage => "manage",
        }
    }
}

impl fmt::Display for OrderedLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The level a grant assigns (HB-ACCESS-017): one of the ordered levels of [`OrderedLevel`], or
/// the separate `Submit` level, which lets a principal upload into a folder and see only their
/// own uploads. `Submit` stands outside the ladder: it neither includes the ordered levels nor
/// is included by them, and the evaluator reports it on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Metadata and the viewer.
    Read,
    /// Original files as well.
    Download,
    /// Markups, issues and comments as well.
    Comment,
    /// New documents and versions as well.
    Upload,
    /// Metadata, rename, move, delete and locks as well.
    Edit,
    /// Permissions, folder settings and subfolders as well.
    Manage,
    /// Upload into the folder and see only the own uploads; outside the ladder.
    Submit,
}

impl Level {
    /// Every level, ordered ladder first, `Submit` last.
    pub const ALL: [Self; 7] = [
        Self::Read,
        Self::Download,
        Self::Comment,
        Self::Upload,
        Self::Edit,
        Self::Manage,
        Self::Submit,
    ];

    /// The ordered level of the ladder, or `None` for `Submit`.
    #[must_use]
    pub const fn ordered(self) -> Option<OrderedLevel> {
        match self {
            Self::Read => Some(OrderedLevel::Read),
            Self::Download => Some(OrderedLevel::Download),
            Self::Comment => Some(OrderedLevel::Comment),
            Self::Upload => Some(OrderedLevel::Upload),
            Self::Edit => Some(OrderedLevel::Edit),
            Self::Manage => Some(OrderedLevel::Manage),
            Self::Submit => None,
        }
    }
}

impl From<OrderedLevel> for Level {
    fn from(level: OrderedLevel) -> Self {
        match level {
            OrderedLevel::Read => Self::Read,
            OrderedLevel::Download => Self::Download,
            OrderedLevel::Comment => Self::Comment,
            OrderedLevel::Upload => Self::Upload,
            OrderedLevel::Edit => Self::Edit,
            OrderedLevel::Manage => Self::Manage,
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Read => "read",
            Self::Download => "download",
            Self::Comment => "comment",
            Self::Upload => "upload",
            Self::Edit => "edit",
            Self::Manage => "manage",
            Self::Submit => "submit",
        })
    }
}

/// The principals a grant can name (HB-ACCESS-018). Which principals apply to one acting user —
/// their account, groups, company, project roles or service account — is resolved before
/// evaluation; the evaluator works on the grants of one acting principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Principal {
    /// A user account.
    User(UserId),
    /// An organization group.
    Group(GroupId),
    /// A company of the organization.
    Company(CompanyId),
    /// A project role.
    Role(RoleId),
    /// A service account.
    ServiceAccount(ServiceAccountId),
}

/// The scope a level grant applies to ([ADR-0004]): organization, project, folder or module.
/// Rights on a record type are not a scope; see [`RecordGrant`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Everything of one organization.
    Organization(OrgId),
    /// One project.
    Project(ProjectId),
    /// One folder and, through inheritance, its subfolders.
    Folder(FolderId),
    /// One module configuration of a project; module grants carry module administration
    /// (HB-ACCESS-022), never folder levels.
    Module(ModuleId),
}

impl Scope {
    /// Whether a grant on this scope applies to `target`.
    ///
    /// Organization and project grants apply by identity. A folder grant applies when the folder
    /// is on the target's path and every folder below it on that path inherits its grants
    /// (HB-ACCESS-019); the target folder itself always receives its own grants. A module grant
    /// never covers a folder target.
    #[must_use]
    pub fn covers(&self, target: &Target) -> bool {
        match self {
            Self::Organization(organization) => *organization == target.organization,
            Self::Project(project) => *project == target.project,
            Self::Folder(folder) => target
                .folders
                .iter()
                .position(|node| node.id == *folder)
                .is_some_and(|at| target.folders[at + 1..].iter().all(|node| node.inherits)),
            Self::Module(_) => false,
        }
    }
}

/// One grant: a principal holds `level` on `scope` until it expires (HB-ACCESS-018,
/// HB-ACCESS-026).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    /// Where the grant applies.
    pub scope: Scope,
    /// Who receives it.
    pub principal: Principal,
    /// What it allows.
    pub level: Level,
    /// Unix milliseconds of the moment the server removes the grant; `None` never expires.
    pub expires_at_unix_millis: Option<u64>,
}

impl Grant {
    /// Whether the grant still applies at `now_unix_millis`: removed at expiry, so it applies
    /// strictly before the instant.
    #[must_use]
    pub fn applies_at(&self, now_unix_millis: u64) -> bool {
        self.expires_at_unix_millis
            .is_none_or(|expires| now_unix_millis < expires)
    }
}

/// The maximum level one state imposes on one principal (HB-ACCESS-020). A container state or a
/// lifecycle state owns its caps; the caller passes the caps of the state in effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateCap {
    /// The state that owns the cap.
    pub state: StateRef,
    /// Who is capped.
    pub principal: Principal,
    /// The highest ordered level the state still allows.
    pub max_level: OrderedLevel,
}

/// A container state or a lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateRef {
    /// A container state of one project.
    Container(ContainerStateId),
    /// A lifecycle state.
    Lifecycle(LifecycleStateId),
}

/// What the evaluator is asked about: the organization, the project and the path of folders from
/// the project root down to the folder in question, whose last node is that folder. An empty
/// path asks about the project itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// The organization of the check; organization grants cover everything in it.
    pub organization: OrgId,
    /// The project of the check.
    pub project: ProjectId,
    /// The folder path, outermost first.
    pub folders: Vec<FolderNode>,
}

/// One folder on the target's path, with its inheritance flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderNode {
    /// The folder.
    pub id: FolderId,
    /// Whether this folder inherits grants from its parent (HB-ACCESS-019). `false` breaks
    /// inheritance: folders below keep only their own grants, and organization and project
    /// grants.
    pub inherits: bool,
}

/// One right on the records of one record type (HB-ACCESS-021). The read variants are separate
/// rights, not levels: the record module checks the narrowest one that applies to a record, and
/// lists are filtered per variant in SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordRight {
    /// Create records of the type.
    Create,
    /// Read every record of the type.
    ReadAll,
    /// Read the records of the principal's own company.
    ReadOwnCompany,
    /// Read the records the principal authored or is assigned to.
    ReadOwnAndAssigned,
    /// Edit records of the type.
    Edit,
    /// Change the status of records along their workflow.
    Transition,
    /// Delete records of the type.
    Delete,
    /// Configure the record type.
    Administer,
}

impl RecordRight {
    /// Every right, in declaration order.
    pub const ALL: [Self; 8] = [
        Self::Create,
        Self::ReadAll,
        Self::ReadOwnCompany,
        Self::ReadOwnAndAssigned,
        Self::Edit,
        Self::Transition,
        Self::Delete,
        Self::Administer,
    ];
}

/// The rights one principal holds on one record type (HB-ACCESS-021). Field visibility follows
/// with the record field model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordGrant {
    /// The record type.
    pub record_type: RecordTypeId,
    /// Who receives the rights.
    pub principal: Principal,
    /// What the principal may do.
    pub rights: BTreeSet<RecordRight>,
}

impl RecordGrant {
    /// Whether the principal holds `right` on the record type.
    #[must_use]
    pub fn permits(&self, right: RecordRight) -> bool {
        self.rights.contains(&right)
    }
}

/// The evaluator's answer (HB-ACCESS-023): the effective level with the grant and the cap that
/// produced it, by position in the inputs the caller passed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    /// The highest ordered level among the applicable grants, limited by the state caps;
    /// `None` when no applicable grant exists: no access.
    pub level: Option<OrderedLevel>,
    /// Whether an applicable `Submit` grant exists. `Submit` stands outside the ladder, so it is
    /// reported beside the level and no state cap limits it.
    pub submit: bool,
    /// The position in `grants` of the first grant that reached the level before caps.
    pub from_grant: Option<usize>,
    /// The position in `caps` of the first cap that limited the level below the folder level.
    pub capped_by: Option<usize>,
}

impl Explanation {
    /// Whether the effective level reaches `required`: the evaluator's single check.
    #[must_use]
    pub fn permits(&self, required: OrderedLevel) -> bool {
        self.level.is_some_and(|level| level >= required)
    }
}

/// Computes the effective access of one principal on `target` ([ADR-0004]): the maximum of the
/// applicable grants, then the minimum with the applicable state caps (HB-ACCESS-020).
///
/// `grants` holds the grants that name the acting principal; `caps` holds the caps of the state
/// in effect for that principal. Both stay in the order the caller loaded them, and ties keep
/// the first row. Caps limit the ordered ladder only; `Submit` is a folder capability and is
/// reported uncapged.
#[must_use]
pub fn evaluate(
    grants: &[Grant],
    target: &Target,
    caps: &[StateCap],
    now_unix_millis: u64,
) -> Explanation {
    let (reached, submit) = highest_reached(grants, target, now_unix_millis);
    let cap = strongest_cap(caps);
    let (level, capped_by) = match (reached, cap) {
        (None, _) => (None, None),
        (Some((folder_level, _)), Some((cap_level, cap_index))) if cap_level < folder_level => {
            (Some(cap_level), Some(cap_index))
        }
        (Some((folder_level, _)), _) => (Some(folder_level), None),
    };
    Explanation {
        level,
        submit,
        from_grant: reached.map(|(_, index)| index),
        capped_by,
    }
}

/// The first applicable grant with the highest ordered level, and whether a `Submit` grant
/// applies.
fn highest_reached(
    grants: &[Grant],
    target: &Target,
    now_unix_millis: u64,
) -> (Option<(OrderedLevel, usize)>, bool) {
    let mut reached: Option<(OrderedLevel, usize)> = None;
    let mut submit = false;
    for (index, grant) in grants.iter().enumerate() {
        if !grant.applies_at(now_unix_millis) || !grant.scope.covers(target) {
            continue;
        }
        if let Some(level) = grant.level.ordered() {
            if reached.is_none_or(|(current, _)| level > current) {
                reached = Some((level, index));
            }
        } else {
            submit = true;
        }
    }
    (reached, submit)
}

/// The first cap with the lowest maximum.
fn strongest_cap(caps: &[StateCap]) -> Option<(OrderedLevel, usize)> {
    let mut strongest: Option<(OrderedLevel, usize)> = None;
    for (index, cap) in caps.iter().enumerate() {
        if strongest.is_none_or(|(current, _)| cap.max_level < current) {
            strongest = Some((cap.max_level, index));
        }
    }
    strongest
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_base::id::Identifier;
    use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

    /// The instant the matrix tests evaluate at.
    const NOW: u64 = 1_000_000;

    fn user() -> Principal {
        Principal::User(UserId::from_u128(7))
    }

    fn grant(scope: Scope, level: Level) -> Grant {
        Grant {
            scope,
            principal: user(),
            level,
            expires_at_unix_millis: None,
        }
    }

    fn cap(max_level: OrderedLevel) -> StateCap {
        StateCap {
            state: StateRef::Container(ContainerStateId::from_u128(5)),
            principal: user(),
            max_level,
        }
    }

    /// The path of the matrix tests: two folders below the project root, all inheriting.
    fn target() -> Target {
        Target {
            organization: OrgId::from_u128(1),
            project: ProjectId::from_u128(2),
            folders: vec![
                FolderNode {
                    id: FolderId::from_u128(10),
                    inherits: true,
                },
                FolderNode {
                    id: FolderId::from_u128(11),
                    inherits: true,
                },
                FolderNode {
                    id: FolderId::from_u128(12),
                    inherits: true,
                },
            ],
        }
    }

    /// Every combination of `n` values drawn from `values`, in generation order.
    fn products<T: Copy>(values: &[T], count: usize) -> Vec<Vec<T>> {
        let mut out = vec![Vec::new()];
        for _ in 0..count {
            let mut next = Vec::new();
            for combo in &out {
                for &value in values {
                    let mut combo = combo.clone();
                    combo.push(value);
                    next.push(combo);
                }
            }
            out = next;
        }
        out
    }

    fn grants_on_leaf(levels: &[Level]) -> Vec<Grant> {
        levels
            .iter()
            .map(|&level| grant(Scope::Folder(FolderId::from_u128(12)), level))
            .collect()
    }

    fn caps_of(levels: &[OrderedLevel]) -> Vec<StateCap> {
        levels.iter().map(|&level| cap(level)).collect()
    }

    /// The reference implementation of [`evaluate`] (the testing strategy of the architecture
    /// overview): deliberately naive — it collects, sorts and picks — and must agree with the
    /// evaluator on every input.
    fn reference(grants: &[Grant], target: &Target, caps: &[StateCap], now: u64) -> Explanation {
        let mut applicable: Vec<(usize, OrderedLevel)> = Vec::new();
        let mut submit = false;
        for (index, grant) in grants.iter().enumerate() {
            if grant
                .expires_at_unix_millis
                .is_some_and(|expires| now >= expires)
            {
                continue;
            }
            if !reference_covers(&grant.scope, target) {
                continue;
            }
            match grant.level.ordered() {
                Some(level) => applicable.push((index, level)),
                None => submit = true,
            }
        }
        applicable.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let winner = applicable.first().map(|&(index, level)| (index, level));
        let mut sorted: Vec<(usize, OrderedLevel)> = caps
            .iter()
            .enumerate()
            .map(|(index, cap)| (index, cap.max_level))
            .collect();
        sorted.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        let cap = sorted.first().copied();
        match winner {
            None => Explanation {
                level: None,
                submit,
                from_grant: None,
                capped_by: None,
            },
            Some((index, level)) => {
                if let Some((cap_index, cap_level)) =
                    cap.filter(|&(_, cap_level)| cap_level < level)
                {
                    Explanation {
                        level: Some(cap_level),
                        submit,
                        from_grant: Some(index),
                        capped_by: Some(cap_index),
                    }
                } else {
                    Explanation {
                        level: Some(level),
                        submit,
                        from_grant: Some(index),
                        capped_by: None,
                    }
                }
            }
        }
    }

    /// The reference's own notion of scope applicability, written independently of
    /// [`Scope::covers`].
    fn reference_covers(scope: &Scope, target: &Target) -> bool {
        match scope {
            Scope::Organization(organization) => *organization == target.organization,
            Scope::Project(project) => *project == target.project,
            Scope::Folder(folder) => {
                let mut on_path = false;
                let mut below_inherits = true;
                for node in &target.folders {
                    if on_path {
                        below_inherits = below_inherits && node.inherits;
                    }
                    if node.id == *folder {
                        on_path = true;
                    }
                }
                on_path && below_inherits
            }
            Scope::Module(_) => false,
        }
    }

    #[test]
    fn level_order_follows_the_ladder() {
        assert_eq!(OrderedLevel::ALL.len(), 6);
        assert!(OrderedLevel::ALL.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(
            OrderedLevel::ALL.map(OrderedLevel::as_str),
            ["read", "download", "comment", "upload", "edit", "manage"]
        );
        for ordered in OrderedLevel::ALL {
            let level = Level::from(ordered);
            assert_eq!(level.ordered(), Some(ordered));
        }
        assert_eq!(Level::Submit.ordered(), None);
        assert_eq!(
            Level::ALL.map(|level| level.to_string()),
            [
                "read", "download", "comment", "upload", "edit", "manage", "submit"
            ]
        );
    }

    #[test]
    fn exhaustive_level_and_cap_matrix_matches_the_reference() {
        for grant_count in 0..=3 {
            for grant_levels in products(&Level::ALL, grant_count).iter() {
                let grants = grants_on_leaf(grant_levels);
                for cap_count in 0..=2 {
                    for cap_levels in products(&OrderedLevel::ALL, cap_count).iter() {
                        let caps = caps_of(cap_levels);
                        let expected = reference(&grants, &target(), &caps, NOW);
                        assert_eq!(evaluate(&grants, &target(), &caps, NOW), expected);
                    }
                }
            }
        }
    }

    #[test]
    fn exhaustive_expiry_matrix_matches_the_reference() {
        let expiries = [
            None,
            Some(NOW - 1),
            Some(NOW),
            Some(NOW + 1),
            Some(u64::MAX),
        ];
        for grant_count in 0..=2 {
            for levels in products(&Level::ALL, grant_count).iter() {
                for expires in products(&expiries, grant_count).iter() {
                    let grants: Vec<Grant> = levels
                        .iter()
                        .zip(expires.iter())
                        .map(|(&level, &expires)| Grant {
                            level,
                            expires_at_unix_millis: expires,
                            ..grant(Scope::Folder(FolderId::from_u128(12)), Level::Read)
                        })
                        .collect();
                    for cap_count in 0..=1 {
                        for cap_levels in products(&OrderedLevel::ALL, cap_count).iter() {
                            let caps = caps_of(cap_levels);
                            let expected = reference(&grants, &target(), &caps, NOW);
                            assert_eq!(evaluate(&grants, &target(), &caps, NOW), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn exhaustive_scope_and_inheritance_matrix_matches_the_reference() {
        for depth in 0..=3 {
            for flags in products(&[true, false], depth).iter() {
                let mut target = target();
                target.folders = flags
                    .iter()
                    .enumerate()
                    .map(|(at, &inherits)| FolderNode {
                        id: FolderId::from_u128(20 + u128::try_from(at).unwrap()),
                        inherits,
                    })
                    .collect();
                let mut scopes = vec![
                    Scope::Organization(target.organization),
                    Scope::Project(target.project),
                    Scope::Organization(OrgId::from_u128(99)),
                    Scope::Project(ProjectId::from_u128(99)),
                    Scope::Module(ModuleId::from_u128(30)),
                    Scope::Folder(FolderId::from_u128(99)),
                ];
                for node in &target.folders {
                    scopes.push(Scope::Folder(node.id));
                }
                for scope in &scopes {
                    for &level in &Level::ALL {
                        let grants = vec![grant(*scope, level)];
                        for cap_levels in products(&OrderedLevel::ALL, 1).iter() {
                            let caps = caps_of(cap_levels);
                            let expected = reference(&grants, &target, &caps, NOW);
                            assert_eq!(evaluate(&grants, &target, &caps, NOW), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn exhaustive_record_right_matrix() {
        for count in 0..=2 {
            for rights in products(&RecordRight::ALL, count).iter() {
                let set: BTreeSet<RecordRight> = rights.iter().copied().collect();
                let record_grant = RecordGrant {
                    record_type: RecordTypeId::from_u128(3),
                    principal: user(),
                    rights: set.clone(),
                };
                for &right in &RecordRight::ALL {
                    assert_eq!(record_grant.permits(right), set.contains(&right));
                }
                let mut more = record_grant.clone();
                more.rights.extend(RecordRight::ALL);
                for &right in &RecordRight::ALL {
                    assert!(more.permits(right));
                }
            }
        }
    }

    #[test]
    fn state_cap_limits_the_folder_level_and_is_explained() {
        let grants = vec![grant(
            Scope::Organization(OrgId::from_u128(1)),
            Level::Manage,
        )];
        let caps = vec![cap(OrderedLevel::Download)];
        let explanation = evaluate(&grants, &target(), &caps, NOW);
        assert_eq!(explanation.level, Some(OrderedLevel::Download));
        assert_eq!(explanation.from_grant, Some(0));
        assert_eq!(explanation.capped_by, Some(0));
        assert!(explanation.permits(OrderedLevel::Download));
        assert!(!explanation.permits(OrderedLevel::Comment));
    }

    #[test]
    fn submit_is_reported_beside_the_level_and_is_not_capped() {
        let grants = vec![grant(Scope::Folder(FolderId::from_u128(12)), Level::Submit)];
        let caps = vec![cap(OrderedLevel::Read)];
        let explanation = evaluate(&grants, &target(), &caps, NOW);
        assert_eq!(explanation.level, None);
        assert!(explanation.submit);
        assert!(!explanation.permits(OrderedLevel::Read));
        let with_read = [
            grant(Scope::Folder(FolderId::from_u128(12)), Level::Submit),
            grant(Scope::Project(ProjectId::from_u128(2)), Level::Read),
        ];
        let explanation = evaluate(&with_read, &target(), &caps, NOW);
        assert_eq!(explanation.level, Some(OrderedLevel::Read));
        assert!(explanation.submit);
        assert_eq!(explanation.from_grant, Some(1));
    }

    #[test]
    fn expired_grants_do_not_apply() {
        let expired = Grant {
            expires_at_unix_millis: Some(NOW),
            ..grant(Scope::Project(ProjectId::from_u128(2)), Level::Manage)
        };
        assert!(!expired.applies_at(NOW));
        let explanation = evaluate(&[expired], &target(), &[cap(OrderedLevel::Read)], NOW);
        assert_eq!(explanation.level, None);
        let active = Grant {
            expires_at_unix_millis: Some(NOW + 1),
            ..grant(Scope::Project(ProjectId::from_u128(2)), Level::Manage)
        };
        assert!(active.applies_at(NOW));
        let explanation = evaluate(&[active], &target(), &[], NOW);
        assert_eq!(explanation.level, Some(OrderedLevel::Manage));
    }

    #[test]
    fn broken_inheritance_cuts_folders_above_but_not_project_and_organization() {
        let mut target = target();
        target.folders[1].inherits = false;
        let grants = vec![
            grant(Scope::Organization(OrgId::from_u128(1)), Level::Read),
            grant(Scope::Project(ProjectId::from_u128(2)), Level::Download),
            grant(Scope::Folder(FolderId::from_u128(10)), Level::Manage),
            grant(Scope::Folder(FolderId::from_u128(11)), Level::Edit),
            grant(Scope::Folder(FolderId::from_u128(12)), Level::Comment),
        ];
        let explanation = evaluate(&grants, &target, &[], NOW);
        assert_eq!(explanation.level, Some(OrderedLevel::Edit));
        assert_eq!(explanation.from_grant, Some(3));
    }

    #[test]
    fn ties_keep_the_first_row() {
        let grants = vec![
            grant(Scope::Project(ProjectId::from_u128(2)), Level::Edit),
            grant(Scope::Folder(FolderId::from_u128(12)), Level::Edit),
        ];
        let explanation = evaluate(&grants, &target(), &[], NOW);
        assert_eq!(explanation.from_grant, Some(0));
        let caps = vec![cap(OrderedLevel::Download), cap(OrderedLevel::Download)];
        let explanation = evaluate(&grants, &target(), &caps, NOW);
        assert_eq!(explanation.capped_by, Some(0));
        assert_eq!(explanation.level, Some(OrderedLevel::Download));
    }

    #[test]
    fn no_grants_mean_no_access_regardless_of_caps() {
        for cap_count in 0..=2 {
            for cap_levels in products(&OrderedLevel::ALL, cap_count).iter() {
                let caps = caps_of(cap_levels);
                let explanation = evaluate(&[], &target(), &caps, NOW);
                assert_eq!(explanation.level, None);
                assert!(!explanation.submit);
                assert_eq!(explanation.from_grant, None);
                assert_eq!(explanation.capped_by, None);
            }
        }
    }

    /// One grant of the composite strategy: the raw tuple, with `tag` picking the scope kind,
    /// `matching` picking the target's own identifier or a foreign one, `position` picking a
    /// folder on the chain.
    type GrantSpec = (u8, bool, u8, u128, u8, u64, bool);

    fn strategy_grant(
        target: &Target,
        chain: &[(u128, bool)],
        (tag, matching, position, payload, level, expires, expires_at_all): GrantSpec,
    ) -> Grant {
        let foreign = Scope::Folder(FolderId::from_u128(payload));
        let scope = match tag % 4 {
            0 => Scope::Organization(if matching {
                target.organization
            } else {
                OrgId::from_u128(payload)
            }),
            1 => Scope::Project(if matching {
                target.project
            } else {
                ProjectId::from_u128(payload)
            }),
            2 => {
                if matching && !chain.is_empty() {
                    let node = chain[usize::from(position) % chain.len()];
                    Scope::Folder(FolderId::from_u128(node.0))
                } else {
                    foreign
                }
            }
            _ => Scope::Module(ModuleId::from_u128(payload)),
        };
        Grant {
            scope,
            principal: Principal::Group(GroupId::from_u128(payload)),
            level: Level::ALL[usize::from(level) % Level::ALL.len()],
            expires_at_unix_millis: expires_at_all.then_some(expires),
        }
    }

    fn strategy_cap(payload: u128, level: u8) -> StateCap {
        StateCap {
            state: StateRef::Lifecycle(LifecycleStateId::from_u128(payload)),
            principal: Principal::ServiceAccount(ServiceAccountId::from_u128(payload)),
            max_level: OrderedLevel::ALL[usize::from(level) % OrderedLevel::ALL.len()],
        }
    }

    fn strategy_target(org: u128, project: u128, chain: &[(u128, bool)]) -> Target {
        Target {
            organization: OrgId::from_u128(org),
            project: ProjectId::from_u128(project),
            folders: chain
                .iter()
                .map(|&(id, inherits)| FolderNode {
                    id: FolderId::from_u128(id),
                    inherits,
                })
                .collect(),
        }
    }

    proptest! {
        /// The evaluator agrees with the reference implementation on random inputs.
        #[test]
        fn evaluator_agrees_with_the_reference(
            org in any::<u128>(),
            project in any::<u128>(),
            chain in proptest::collection::vec((any::<u128>(), any::<bool>()), 0..5),
            tags in proptest::collection::vec((any::<u8>(), any::<bool>(), any::<u8>(), any::<u128>(), any::<u8>(), any::<u64>(), any::<bool>()), 0..8),
            caps in proptest::collection::vec((any::<u128>(), any::<u8>()), 0..4),
            now in any::<u64>(),
        ) {
            let target = strategy_target(org, project, &chain);
            let grants: Vec<Grant> = tags.iter().map(|tuple: &GrantSpec| {
                strategy_grant(&target, &chain, *tuple)
            }).collect();
            let state_caps: Vec<StateCap> = caps.iter().map(|&(payload, level)| strategy_cap(payload, level)).collect();
            prop_assert_eq!(evaluate(&grants, &target, &state_caps, now), reference(&grants, &target, &state_caps, now));
        }

        /// Adding grants never lowers the level and never removes Submit.
        #[test]
        fn adding_grants_never_lowers_access(
            org in any::<u128>(),
            project in any::<u128>(),
            chain in proptest::collection::vec((any::<u128>(), any::<bool>()), 0..5),
            base in proptest::collection::vec((any::<u8>(), any::<bool>(), any::<u8>(), any::<u128>(), any::<u8>(), any::<u64>(), any::<bool>()), 0..5),
            extra in proptest::collection::vec((any::<u8>(), any::<bool>(), any::<u8>(), any::<u128>(), any::<u8>(), any::<u64>(), any::<bool>()), 0..5),
            caps in proptest::collection::vec((any::<u128>(), any::<u8>()), 0..3),
            now in any::<u64>(),
        ) {
            let target = strategy_target(org, project, &chain);
            let of = |tuples: &Vec<(u8, bool, u8, u128, u8, u64, bool)>| -> Vec<Grant> {
                tuples.iter().map(|tuple: &GrantSpec| {
                    strategy_grant(&target, &chain, *tuple)
                }).collect()
            };
            let state_caps: Vec<StateCap> = caps.iter().map(|&(payload, level)| strategy_cap(payload, level)).collect();
            let before = evaluate(&of(&base), &target, &state_caps, now);
            let mut extended = of(&base);
            extended.extend(of(&extra));
            let after = evaluate(&extended, &target, &state_caps, now);
            prop_assert!(after.level >= before.level);
            prop_assert!(before.submit <= after.submit);
        }

        /// Adding caps never raises the level, and caps never grant access.
        #[test]
        fn adding_caps_never_raises_and_never_grants(
            org in any::<u128>(),
            project in any::<u128>(),
            chain in proptest::collection::vec((any::<u128>(), any::<bool>()), 0..5),
            grants in proptest::collection::vec((any::<u8>(), any::<bool>(), any::<u8>(), any::<u128>(), any::<u8>(), any::<u64>(), any::<bool>()), 0..5),
            base_caps in proptest::collection::vec((any::<u128>(), any::<u8>()), 0..3),
            extra_caps in proptest::collection::vec((any::<u128>(), any::<u8>()), 0..3),
            now in any::<u64>(),
        ) {
            let target = strategy_target(org, project, &chain);
            let grants: Vec<Grant> = grants.iter().map(|tuple: &GrantSpec| {
                strategy_grant(&target, &chain, *tuple)
            }).collect();
            let of = |tuples: &Vec<(u128, u8)>| -> Vec<StateCap> {
                tuples.iter().map(|&(payload, level)| strategy_cap(payload, level)).collect()
            };
            let before = evaluate(&grants, &target, &of(&base_caps), now);
            let mut extended = of(&base_caps);
            extended.extend(of(&extra_caps));
            let after = evaluate(&grants, &target, &extended, now);
            prop_assert!(after.level <= before.level);
            if before.level.is_none() {
                prop_assert!(after.level.is_none());
            }
        }

        /// A grant that expires later never gives less access.
        #[test]
        fn later_expiry_never_lowers_access(
            org in any::<u128>(),
            project in any::<u128>(),
            chain in proptest::collection::vec((any::<u128>(), any::<bool>()), 0..5),
            level in any::<u8>(),
            now in any::<u64>(),
            early in any::<u64>(),
        ) {
            let target = strategy_target(org, project, &chain);
            let later = early.saturating_add(1);
            let base = strategy_grant(&target, &chain, (1, true, 0, 1, level, early, true));
            let early_grant = Grant {
                expires_at_unix_millis: Some(early),
                ..base.clone()
            };
            let later_grant = Grant {
                expires_at_unix_millis: Some(later),
                ..base.clone()
            };
            let permanent = Grant {
                expires_at_unix_millis: None,
                ..base
            };
            let early_access = evaluate(&[early_grant], &target, &[], now);
            let later_access = evaluate(&[later_grant], &target, &[], now);
            let permanent_access = evaluate(&[permanent], &target, &[], now);
            prop_assert!(later_access.level >= early_access.level);
            prop_assert!(permanent_access.level >= later_access.level);
        }

        /// Breaking inheritance never adds access.
        #[test]
        fn breaking_inheritance_never_adds_access(
            org in any::<u128>(),
            project in any::<u128>(),
            chain in proptest::collection::vec((any::<u128>(), any::<bool>()), 0..5),
            grants in proptest::collection::vec((any::<u8>(), any::<bool>(), any::<u8>(), any::<u128>(), any::<u8>(), any::<u64>(), any::<bool>()), 0..6),
            caps in proptest::collection::vec((any::<u128>(), any::<u8>()), 0..3),
            now in any::<u64>(),
        ) {
            let open = strategy_target(org, project, &chain.iter().map(|&(id, _)| (id, true)).collect::<Vec<_>>());
            let broken = strategy_target(org, project, &chain);
            let of = |target: &Target| -> Vec<Grant> {
                grants.iter().map(|tuple: &GrantSpec| {
                    strategy_grant(target, &chain, *tuple)
                }).collect()
            };
            let state_caps: Vec<StateCap> = caps.iter().map(|&(payload, level)| strategy_cap(payload, level)).collect();
            let open_access = evaluate(&of(&open), &open, &state_caps, now);
            let broken_access = evaluate(&of(&broken), &broken, &state_caps, now);
            prop_assert!(broken_access.level <= open_access.level);
            prop_assert!(broken_access.submit <= open_access.submit);
        }
    }
}
