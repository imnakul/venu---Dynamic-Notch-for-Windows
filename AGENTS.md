# Venu desktop app

Read `.agents/PROFILE.local.md` when present. Preserve the existing Venu logo and app icons unless the owner explicitly requests a branding change.

## Release announcements

Check this before every push, including a pull request update, a version bump or a tag. Announcements ship inside Venu with the release.

1. Review all outgoing changes for anything users will notice. For each user-facing addition, change or fix, update `CHANGELOG.md` under Unreleased and add or revise the corresponding pending “What’s new” card in `UNRELEASED` in `src/gui/announcements.rs`. Group related edits into one useful card. Reuse an existing pending ID when refining the same change. For internal-only work, report “No user-facing changes” in the handoff and skip the card.
2. Until that module exists, record the pending announcement copy and destination alongside the Unreleased entry and flag it for transfer before the first release with the panel. See `docs/specs/settings-redesign.md` for the card contract.
3. Give each card a unique stable ID, a short sentence-case title, a plain explanation of the benefit and an action pointing to a supported in-app setting. Keep private data and external scripts out of announcements. Never recycle a published ID or change one to force a repeat notification.
4. Before pushing a release tag or merging a new `Cargo.toml` version into main, compare everything since the previous release with the changelog and pending cards. Either route can start `.github/workflows/release.yml`. Move the applicable cards to `RELEASES` in that same release, newest first, with the actual version and date matching the changelog. Leave future work pending. Never ship placeholders.
5. Verify the release catalogue tests, the offline panel, the bell dot and New badge, the card destinations and read state across restart. Confirm a new release leaves previously read cards read. Report the cards added or updated and any checks still outstanding.

This checklist does not authorize a push, tag, version bump or publication.
