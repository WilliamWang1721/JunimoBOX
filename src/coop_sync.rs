//! Pure host-authoritative planning. A plan is a comparison, not permission:
//! callers must authenticate the host, require both parties' room-scoped opt-in,
//! revalidate the inventory, and verify staged bytes before modifying anything.
use crate::p2p::PeerModSummary;
use std::collections::BTreeMap;

const MAX_HOST_MODS: usize = 4096;
const MAX_LOCAL_MODS: usize = 8192;
const MAX_ID_BYTES: usize = 128;
const MAX_VERSION_BYTES: usize = 96;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LocalModEvidence<'a> {
    pub unique_id: &'a str,
    pub version: &'a str,
    /// The canonical transferable digest from the same scheme the host declared.
    /// Never pass the legacy whole-folder digest here.
    pub content_hash: &'a str,
    pub enabled: bool,
    /// Only true for a locally identified and individually manageable package.
    /// Duplicate/multi-manifest folders or protected packages must not be changed.
    pub automatic_allowed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TransferReason {
    Missing,
    VersionDiffers,
    FilesDiffer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BlockReason {
    InvalidHostId,
    DuplicateHostId,
    UnverifiedHost,
    DuplicateLocalId,
    UnverifiedLocal,
    LocalPackageNeedsReview,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SyncAction {
    Matched,
    Enable { local_index: usize },
    Transfer {
        replace_local_index: Option<usize>,
        reason: TransferReason,
    },
    Blocked { reason: BlockReason },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SyncItem {
    /// Index into the authenticated host snapshot used to compute this plan.
    pub host_index: usize,
    pub action: SyncAction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CatalogIssue {
    HostTooLarge,
    LocalTooLarge,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct SyncPlan {
    /// Ordered by canonical manifest ID; malformed entries follow valid ones.
    pub items: Vec<SyncItem>,
    /// Local extras are never toggled automatically. Enabled extras require review.
    pub enabled_extra_local_indices: Vec<usize>,
    pub catalog_issue: Option<CatalogIssue>,
}

/// Only a bounded, unambiguous identity is accepted for automatic comparison.
/// This is still an identifier, not a filename, destination, or URL.
pub(crate) fn canonical_mod_id(id: &str) -> Option<String> {
    let bytes = id.as_bytes();
    if bytes.len() > MAX_ID_BYTES
        || !bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        || !bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'_' | b'-'))
        || id.contains("..")
    {
        return None;
    }
    Some(id.to_ascii_lowercase())
}

fn has_full_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn verified_version(version: &str) -> bool {
    version.len() <= MAX_VERSION_BYTES
        && crate::updates::compare_mod_versions(version, version).is_some()
}

/// The packaged manifest must identify the same unique Mod as the advertised
/// snapshot, and its staged tree must have the exact canonical transferable digest.
/// Call only after negotiating and validating that digest scheme; a 64-hex
/// value alone cannot distinguish a legacy folder hash. This comparison does
/// not by itself authorize installing code.
pub(crate) fn mod_identity_matches(expected: &PeerModSummary, staged: &PeerModSummary) -> bool {
    let Some(id) = canonical_mod_id(&expected.unique_id) else { return false };
    canonical_mod_id(&staged.unique_id).is_some_and(|candidate| candidate == id)
        && verified_version(&expected.version)
        && verified_version(&staged.version)
        && crate::updates::compare_mod_versions(&expected.version, &staged.version)
            == Some(std::cmp::Ordering::Equal)
        && has_full_hash(&expected.content_hash)
        && has_full_hash(&staged.content_hash)
        && expected.content_hash.eq_ignore_ascii_case(&staged.content_hash)
}

/// Both inputs must use the negotiated canonical transferable digest. Do not
/// build an automatic plan if the host announced only legacy folder hashes.
pub(crate) fn plan_host_mods(host: &[PeerModSummary], local: &[LocalModEvidence<'_>]) -> SyncPlan {
    let catalog_issue = if host.len() > MAX_HOST_MODS {
        Some(CatalogIssue::HostTooLarge)
    } else if local.len() > MAX_LOCAL_MODS {
        Some(CatalogIssue::LocalTooLarge)
    } else {
        None
    };
    if catalog_issue.is_some() {
        return SyncPlan { catalog_issue, ..SyncPlan::default() };
    }

    let mut plan = SyncPlan::default();
    let mut host_by_id = BTreeMap::<String, Vec<usize>>::new();
    let mut invalid_host = Vec::new();
    for (index, item) in host.iter().enumerate() {
        match canonical_mod_id(&item.unique_id) {
            Some(id) => host_by_id.entry(id).or_default().push(index),
            None => invalid_host.push(index),
        }
    }

    let mut local_by_id = BTreeMap::<String, Vec<usize>>::new();
    for (index, item) in local.iter().enumerate() {
        let id = canonical_mod_id(item.unique_id);
        if item.enabled && id.as_ref().is_none_or(|key| !host_by_id.contains_key(key)) {
            plan.enabled_extra_local_indices.push(index);
        }
        if let Some(id) = id {
            local_by_id.entry(id).or_default().push(index);
        }
    }

    use BlockReason::*;
    use SyncAction::*;
    for (key, candidates) in host_by_id {
        if candidates.len() != 1 {
            plan.items.extend(candidates.into_iter().map(|host_index| SyncItem {
                host_index, action: Blocked { reason: DuplicateHostId },
            }));
            continue;
        }
        let host_index = candidates[0];
        let desired = &host[host_index];
        let action = if !verified_version(&desired.version) || !has_full_hash(&desired.content_hash) {
            Blocked { reason: UnverifiedHost }
        } else {
            match local_by_id.get(&key).map(Vec::as_slice).unwrap_or_default() {
                [] => Transfer { replace_local_index: None, reason: TransferReason::Missing },
                &[local_index] => {
                    let installed = &local[local_index];
                    if !verified_version(installed.version) || !has_full_hash(installed.content_hash) {
                        Blocked { reason: UnverifiedLocal }
                    } else {
                        let version_equal = crate::updates::compare_mod_versions(&desired.version, installed.version)
                            == Some(std::cmp::Ordering::Equal);
                        let files_equal = desired.content_hash.eq_ignore_ascii_case(installed.content_hash);
                        match (version_equal, files_equal, installed.enabled, installed.automatic_allowed) {
                            (true, true, true, _) => Matched,
                            (_, _, _, false) => Blocked { reason: LocalPackageNeedsReview },
                            (true, true, false, true) => Enable { local_index },
                            (false, _, _, true) => Transfer {
                                replace_local_index: Some(local_index),
                                reason: TransferReason::VersionDiffers,
                            },
                            _ => Transfer {
                                replace_local_index: Some(local_index),
                                reason: TransferReason::FilesDiffer,
                            },
                        }
                    }
                }
                _ => Blocked { reason: DuplicateLocalId },
            }
        };
        plan.items.push(SyncItem { host_index, action });
    }
    plan.items.extend(invalid_host.into_iter().map(|host_index| SyncItem {
        host_index, action: Blocked { reason: InvalidHostId },
    }));
    plan
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReadinessStage {
    Connecting,
    Authenticating,
    WaitingForHost,
    CheckingMods,
    ApplyingMods,
    NeedsReview,
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Readiness {
    pub percent: u8,
    pub stage: ReadinessStage,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadinessInput<'a> {
    pub connected: bool,
    pub authenticated: bool,
    pub admitted: bool,
    pub compatible: bool,
    pub host_manifest_verified: bool,
    pub pending_apply: bool,
    pub failed_apply: bool,
    /// Recompute from the verified on-disk inventory after an install or toggle.
    pub plan: Option<&'a SyncPlan>,
}

pub(crate) fn readiness(input: ReadinessInput<'_>) -> Readiness {
    use ReadinessStage::*;
    let state = |percent, stage| Readiness { percent, stage };
    if !input.connected {
        return state(0, Connecting);
    }
    if !input.authenticated {
        return state(20, Authenticating);
    }
    if !input.compatible {
        return state(35, NeedsReview);
    }
    if !input.admitted {
        return state(40, WaitingForHost);
    }
    let Some(plan) = input.plan.filter(|_| input.host_manifest_verified) else {
        return state(55, if input.failed_apply { NeedsReview } else { CheckingMods });
    };

    let matched = plan.items.iter().filter(|item| item.action == SyncAction::Matched).count();
    let base = if plan.items.is_empty() {
        if plan.catalog_issue.is_some() { 55 } else { 99 }
    } else {
        55 + (44 * matched / plan.items.len()) as u8
    };
    if input.failed_apply || plan.catalog_issue.is_some() || !plan.enabled_extra_local_indices.is_empty()
        || plan.items.iter().any(|item| matches!(item.action, SyncAction::Blocked { .. }))
    {
        return state(base, NeedsReview);
    }
    if input.pending_apply || matched != plan.items.len() {
        return state(base, if input.pending_apply { ApplyingMods } else { CheckingMods });
    }
    state(100, Ready)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(id: &str, version: &str, digit: char) -> PeerModSummary {
        PeerModSummary {
            unique_id: id.into(),
            name: id.into(),
            version: version.into(),
            nexus_id: None,
            content_hash: digit.to_string().repeat(64),
        }
    }

    fn local(item: &PeerModSummary, enabled: bool) -> LocalModEvidence<'_> {
        LocalModEvidence {
            unique_id: &item.unique_id, version: &item.version,
            content_hash: &item.content_hash, enabled, automatic_allowed: true,
        }
    }

    #[test]
    fn matching_disabled_missing_version_and_content_are_distinct() {
        let host = [
            summary("pack.version", "3.0", '1'),
            summary("pack.disable", "1.2.0", '2'),
            summary("pack.absent", "1.0", '3'),
            summary("pack.bytes", "2", '4'),
            summary("pack.enabled", "2", '5'),
        ];
        let older = summary("Pack.Version", "2.0", '6');
        let disabled = summary("PACK.DISABLE", "v1.2", '2');
        let edited = summary("pack.bytes", "2.0.0", '0');
        let enabled = summary("pack.enabled", "2.0", '5');
        let extra = summary("solo.extra", "1", '8');
        let plan = plan_host_mods(&host, &[
            local(&older, true), local(&disabled, false), local(&edited, true),
            local(&enabled, true), local(&extra, true),
        ]);
        use SyncAction::*;
        use TransferReason::*;
        assert_eq!(plan.items, vec![
            SyncItem { host_index: 2, action: Transfer { replace_local_index: None, reason: Missing } },
            SyncItem { host_index: 3, action: Transfer { replace_local_index: Some(2), reason: FilesDiffer } },
            SyncItem { host_index: 1, action: Enable { local_index: 1 } },
            SyncItem { host_index: 4, action: Matched },
            SyncItem { host_index: 0, action: Transfer { replace_local_index: Some(0), reason: VersionDiffers } },
        ]);
        assert_eq!(plan.enabled_extra_local_indices, [4]);
    }

    #[test]
    fn rejects_duplicates_unverified_and_nonmanageable_packages() {
        let mut invalid_hash = summary("broken.host", "1.0", 'a');
        invalid_hash.content_hash = "abc012".into();
        let host = [
            summary("../../not-an-id", "1", 'f'),
            summary("duplicate.id", "1", '1'),
            summary("Duplicate.ID", "1", '1'),
            invalid_hash,
            summary("duplicate.local", "1", '3'),
            summary("unsafe.folder", "1", '3'),
            summary("unknown.local", "1", '3'),
        ];
        let dup_1 = summary("duplicate.local", "1", '3');
        let dup_2 = summary("DUPLICATE.local", "1", '3');
        let compound = summary("unsafe.folder", "1", '3');
        let unknown = summary("unknown.local", "not-a-version", '3');
        let plan = plan_host_mods(&host, &[
            local(&dup_1, true), local(&dup_2, false),
            LocalModEvidence { automatic_allowed: false, ..local(&compound, false) },
            local(&unknown, false),
        ]);
        use BlockReason::*;
        let reasons = [InvalidHostId, DuplicateHostId, DuplicateHostId, UnverifiedHost,
                       DuplicateLocalId, LocalPackageNeedsReview, UnverifiedLocal];
        assert_eq!(plan.items.len(), reasons.len());
        assert!(plan.items.iter().all(|item|
            item.action == SyncAction::Blocked { reason: reasons[item.host_index] }
        ));
    }

    #[test]
    fn verified_staging_does_not_accept_name_version_or_hash_substitution() {
        let expected = summary("Example.Mod", "1.2", 'A');
        let same = summary("example.mod", "1.2.0+build", 'a');
        assert!(mod_identity_matches(&expected, &same));
        assert!(!mod_identity_matches(&expected, &summary("another.mod", "1.2", 'A')));
        assert!(!mod_identity_matches(&expected, &summary("example.mod", "1.2.1", 'A')));
        assert!(!mod_identity_matches(&expected, &summary("example.mod", "1.2", 'b')));
        assert!(!mod_identity_matches(&summary("example.mod", "", 'A'), &same));
        assert!(!mod_identity_matches(&summary("example.mod", "1.2", 'x'), &same));
    }

    #[test]
    fn cannot_show_100_until_host_and_exact_local_mods_are_verified() {
        let m = summary("room.mod", "1", 'd');
        let extra = summary("solo.extra", "1", '8');
        let verified = plan_host_mods(&[m.clone()], &[local(&m, true), local(&extra, false)]);
        let extra_on = plan_host_mods(&[m.clone()], &[local(&m, true), local(&extra, true)]);
        let disabled = plan_host_mods(&[m.clone()], &[local(&m, false)]);
        let missing = plan_host_mods(&[m], &[]);
        let ready = ReadinessInput {
            connected: true, authenticated: true, admitted: true, compatible: true,
            host_manifest_verified: true, pending_apply: false, failed_apply: false,
            plan: Some(&verified),
        };
        assert_eq!(readiness(ready), Readiness { percent: 100, stage: ReadinessStage::Ready });
        for blocked in [
            ReadinessInput { connected: false, ..ready },
            ReadinessInput { authenticated: false, ..ready },
            ReadinessInput { admitted: false, ..ready },
            ReadinessInput { compatible: false, ..ready },
            ReadinessInput { host_manifest_verified: false, ..ready },
            ReadinessInput { failed_apply: true, ..ready },
            ReadinessInput { pending_apply: true, ..ready },
            ReadinessInput { plan: Some(&extra_on), ..ready },
            ReadinessInput { plan: Some(&disabled), ..ready },
            ReadinessInput { plan: Some(&missing), ..ready },
            ReadinessInput { plan: None, ..ready },
        ] {
            assert!(readiness(blocked).percent < 100, "{blocked:?}");
        }
    }

    #[test]
    fn limits_fail_closed_without_creating_transfer_items() {
        let item = summary("valid.mod", "1", '1');
        let over = vec![item.clone(); MAX_HOST_MODS + 1];
        let plan = plan_host_mods(&over, &[]);
        assert!(plan.items.is_empty());
        assert_eq!(plan.catalog_issue, Some(CatalogIssue::HostTooLarge));
        let over_local = vec![local(&item, false); MAX_LOCAL_MODS + 1];
        let plan = plan_host_mods(&[], &over_local);
        assert!(plan.items.is_empty());
        assert_eq!(plan.catalog_issue, Some(CatalogIssue::LocalTooLarge));
    }
}
