//! Every setting that makes git, or a program git starts that reads git's settings (Git LFS, Git
//! Credential Manager), run something: one table, read by [`runs_a_command`], which the trust
//! check ([`crate::trust`]) asks about each setting of a repository's own.
//!
//! CtrlGit opens a repository without asking when the check finds nothing in it that runs a
//! command, so its safety is this table's completeness: the code reviews found keys missing one
//! at a time (`credential.helper`, `core.worktree`, `pushurl`). The table therefore names every
//! key, those that run nothing too, and `tests/trust_keys_cover_git.rs` fails on any key the git
//! installed prints with `git help --config` that is not in it, so a new version of git that adds
//! a key is noticed. That list is a floor, not the whole: git does not print the keys documented
//! in other pages (`filter.<driver>.process`, `tar.<format>.command`), nor Git LFS's and Git
//! Credential Manager's: those rows are kept by hand ([`NOT_LISTED_BY_GIT`], [`GIT_LFS`],
//! [`GIT_CREDENTIAL_MANAGER`]).
//!
//! A pattern is `section.name` or `section.subsection.name`, as git writes keys; `*` stands for
//! any subsection (or any part of one, `customtransfer.*`) or any name, git's placeholders
//! (`<name>`, `<driver>`, `<url>`) written as `*`. Sections and names are case-insensitive, as in
//! git; subsections are compared case-insensitively too, which can only count more keys. When
//! several rows match a key, the most precise one wins: a name over `*`, then a subsection
//! written out over a pattern. A key no row matches is one neither git nor those programs know:
//! it runs nothing.
//!
//! Where the documentation does not say clearly whether a key runs something, it is counted
//! among those that run (the plan `docs/reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`, phase 1,
//! lists them).

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::path::Path;
use std::sync::OnceLock;

/// What git does with a setting's value.
#[derive(Debug, Clone, Copy)]
pub enum Class {
    /// Runs nothing, whatever the value.
    Nothing,
    /// Any value that is not empty is a command, a program or a script git runs (or one that
    /// gets the user's credentials).
    Runs,
    /// Runs a command for the values the rule says.
    RunsIf(fn(&Setting<'_>) -> bool),
    /// Runs only when the user types it (`alias.*`), except where the rule says git calls it on
    /// its own.
    WhenCalled(fn(&Setting<'_>) -> bool),
    /// Judged by a check of its own in [`crate::trust`], named here, that needs more than the
    /// one value (the folder it leads to, the other scopes' settings).
    OwnCheck(&'static str),
}

/// A setting of the repository, as a rule reads it.
pub struct Setting<'a> {
    /// The section, in lower case.
    pub section: &'a str,
    /// The subsection as written, empty when there is none or it is written empty.
    pub subsection: &'a str,
    /// The name, in lower case.
    pub name: &'a str,
    /// The whole key, in lower case.
    pub key: &'a str,
    /// The value without the blanks around it.
    pub value: &'a str,
    /// The value exactly as written.
    pub as_written: &'a str,
    /// The working tree of the repository whose setting it is, when known: git runs there, and
    /// a repository on disk inside it came with it.
    pub working_tree: Option<&'a Path>,
    /// The names of the remotes the settings define, in every scope: a push destination that
    /// names none of them is a URL to git.
    pub remotes: &'a [String],
}

use Class::{Nothing, OwnCheck, Runs, RunsIf, WhenCalled};

/// Sections whose subsection only says where the setting applies (`credential.<url>.helper`,
/// `http.<url>.proxy`, `sendemail.<identity>.toCmd`, `sideband.<url>.*`): a key with a subsection
/// no row names is the key without it. Git Credential Manager reads every `credential.*` key of
/// its own this way too.
const SCOPED_SECTIONS: &[&str] = &["credential", "http", "sendemail", "sideband"];

/// Sections where a subsection that reads as an option runs a command, whatever the key: a
/// remote named `--upload-pack=<command>` reaches git's command line wherever its name does.
const SUBSECTION_READS_AS_AN_OPTION: &[&str] = &["remote"];

/// Every key `git help --config` prints in Git 2.35 and in Git 2.56.1 (the oldest git CtrlGit
/// was run with when it was made, and the latest), and the wildcards that stand for whole sections of messages and colours.
/// Generated from those lists, then classified by hand; a key a newer git prints goes here.
#[rustfmt::skip]
const GIT_KEYS: &[(&str, Class)] = &[
    ("add.ignoreErrors", Nothing),
    ("add.interactive.useBuiltin", Nothing),
    ("advice.*", Nothing),
    ("alias.*", WhenCalled(rules::git_calls_the_alias)),
    ("alias.*.command", WhenCalled(rules::git_calls_the_alias)),
    ("am.keepcr", Nothing),
    ("am.messageId", Nothing),
    ("am.threeWay", Nothing),
    ("apply.ignoreWhitespace", Nothing),
    ("apply.whitespace", Nothing),
    ("attr.tree", Nothing),
    ("author.email", Nothing),
    ("author.name", Nothing),
    ("bitmapPseudoMerge.*.decay", Nothing),
    ("bitmapPseudoMerge.*.maxMerges", Nothing),
    ("bitmapPseudoMerge.*.pattern", Nothing),
    ("bitmapPseudoMerge.*.sampleRate", Nothing),
    ("bitmapPseudoMerge.*.stableSize", Nothing),
    ("bitmapPseudoMerge.*.stableThreshold", Nothing),
    ("bitmapPseudoMerge.*.threshold", Nothing),
    ("blame.blankBoundary", Nothing),
    ("blame.coloring", Nothing),
    ("blame.date", Nothing),
    ("blame.ignoreRevsFile", Nothing),
    ("blame.markIgnoredLines", Nothing),
    ("blame.markUnblamableLines", Nothing),
    ("blame.showEmail", Nothing),
    ("blame.showRoot", Nothing),
    ("branch.*.deleteMerged", Nothing),
    ("branch.*.description", Nothing),
    ("branch.*.merge", Nothing),
    ("branch.*.mergeOptions", RunsIf(rules::not_an_ordinary_merge_option)),
    ("branch.*.pushRemote", RunsIf(rules::a_push_destination_that_runs_something)),
    ("branch.*.rebase", Nothing),
    ("branch.*.remote", RunsIf(rules::a_push_destination_that_runs_something)),
    ("branch.autoSetupMerge", Nothing),
    ("branch.autoSetupRebase", Nothing),
    ("branch.sort", Nothing),
    ("browser.*.cmd", Runs),
    ("browser.*.path", Runs),
    ("bundle.*", Nothing),
    ("bundle.*.*", Nothing),
    ("bundle.*.uri", Nothing),
    ("bundle.heuristic", Nothing),
    ("bundle.mode", Nothing),
    ("bundle.version", Nothing),
    ("checkout.defaultRemote", Nothing),
    ("checkout.guess", Nothing),
    ("checkout.thresholdForParallelism", Nothing),
    ("checkout.workers", Nothing),
    ("clean.requireForce", Nothing),
    ("clone.defaultRemoteName", Nothing),
    ("clone.filterSubmodules", Nothing),
    ("clone.rejectShallow", Nothing),
    ("color.*", Nothing),
    ("color.*.*", Nothing),
    ("color.advice.hint", Nothing),
    ("color.blame.highlightRecent", Nothing),
    ("color.blame.repeatedLines", Nothing),
    ("color.branch.current", Nothing),
    ("color.branch.local", Nothing),
    ("color.branch.plain", Nothing),
    ("color.branch.remote", Nothing),
    ("color.branch.reset", Nothing),
    ("color.branch.upstream", Nothing),
    ("color.branch.worktree", Nothing),
    ("color.decorate.branch", Nothing),
    ("color.decorate.grafted", Nothing),
    ("color.decorate.HEAD", Nothing),
    ("color.decorate.remoteBranch", Nothing),
    ("color.decorate.stash", Nothing),
    ("color.decorate.tag", Nothing),
    ("color.diff.commit", Nothing),
    ("color.diff.context", Nothing),
    ("color.diff.contextBold", Nothing),
    ("color.diff.contextDimmed", Nothing),
    ("color.diff.frag", Nothing),
    ("color.diff.func", Nothing),
    ("color.diff.meta", Nothing),
    ("color.diff.new", Nothing),
    ("color.diff.newBold", Nothing),
    ("color.diff.newDimmed", Nothing),
    ("color.diff.newMoved", Nothing),
    ("color.diff.newMovedAlternative", Nothing),
    ("color.diff.newMovedAlternativeDimmed", Nothing),
    ("color.diff.newMovedDimmed", Nothing),
    ("color.diff.old", Nothing),
    ("color.diff.oldBold", Nothing),
    ("color.diff.oldDimmed", Nothing),
    ("color.diff.oldMoved", Nothing),
    ("color.diff.oldMovedAlternative", Nothing),
    ("color.diff.oldMovedAlternativeDimmed", Nothing),
    ("color.diff.oldMovedDimmed", Nothing),
    ("color.diff.plain", Nothing),
    ("color.diff.whitespace", Nothing),
    ("color.grep.column", Nothing),
    ("color.grep.context", Nothing),
    ("color.grep.filename", Nothing),
    ("color.grep.function", Nothing),
    ("color.grep.lineNumber", Nothing),
    ("color.grep.match", Nothing),
    ("color.grep.matchContext", Nothing),
    ("color.grep.matchSelected", Nothing),
    ("color.grep.selected", Nothing),
    ("color.grep.separator", Nothing),
    ("color.interactive.error", Nothing),
    ("color.interactive.header", Nothing),
    ("color.interactive.help", Nothing),
    ("color.interactive.plain", Nothing),
    ("color.interactive.prompt", Nothing),
    ("color.interactive.reset", Nothing),
    ("color.push.error", Nothing),
    ("color.remote.error", Nothing),
    ("color.remote.hint", Nothing),
    ("color.remote.success", Nothing),
    ("color.remote.warning", Nothing),
    ("color.status.added", Nothing),
    ("color.status.branch", Nothing),
    ("color.status.changed", Nothing),
    ("color.status.header", Nothing),
    ("color.status.localBranch", Nothing),
    ("color.status.noBranch", Nothing),
    ("color.status.remoteBranch", Nothing),
    ("color.status.unmerged", Nothing),
    ("color.status.untracked", Nothing),
    ("color.status.updated", Nothing),
    ("color.transport.rejected", Nothing),
    ("column.branch", Nothing),
    ("column.clean", Nothing),
    ("column.status", Nothing),
    ("column.tag", Nothing),
    ("column.ui", Nothing),
    ("commit.cleanup", Nothing),
    ("commit.gpgSign", Nothing),
    ("commit.status", Nothing),
    ("commit.template", Nothing),
    ("commit.verbose", Nothing),
    ("commitGraph.changedPaths", Nothing),
    ("commitGraph.changedPathsVersion", Nothing),
    ("commitGraph.generationVersion", Nothing),
    ("commitGraph.maxNewFilters", Nothing),
    ("commitGraph.readChangedPaths", Nothing),
    ("committer.email", Nothing),
    ("committer.name", Nothing),
    ("completion.commands", Nothing),
    ("core.abbrev", Nothing),
    ("core.alternateRefsCommand", Runs),
    ("core.alternateRefsPrefixes", Nothing),
    ("core.askPass", Runs),
    ("core.attributesFile", Nothing),
    ("core.autocrlf", Nothing),
    ("core.bare", Nothing),
    ("core.bigFileThreshold", Nothing),
    ("core.checkRoundtripEncoding", Nothing),
    ("core.checkStat", Nothing),
    ("core.commentChar", RunsIf(rules::not_an_ordinary_comment_text)),
    ("core.commentString", RunsIf(rules::not_an_ordinary_comment_text)),
    ("core.commitGraph", Nothing),
    ("core.compression", Nothing),
    ("core.configLockTimeout", Nothing),
    ("core.createObject", Nothing),
    ("core.deltaBaseCacheLimit", Nothing),
    ("core.editor", Runs),
    ("core.eol", Nothing),
    ("core.excludesFile", Nothing),
    ("core.fileMode", Nothing),
    ("core.filesRefLockTimeout", Nothing),
    ("core.fsmonitor", RunsIf(rules::not_a_boolean)),
    ("core.fsmonitorHookVersion", Nothing),
    ("core.fsync", Nothing),
    ("core.fsyncMethod", Nothing),
    ("core.fsyncObjectFiles", Nothing),
    ("core.gitProxy", Runs),
    ("core.hideDotFiles", Nothing),
    ("core.hooksPath", Runs),
    ("core.ignoreCase", Nothing),
    ("core.ignoreStat", Nothing),
    ("core.lockfilePid", Nothing),
    ("core.logAllRefUpdates", Nothing),
    ("core.looseCompression", Nothing),
    ("core.maxTreeDepth", Nothing),
    ("core.multiPackIndex", Nothing),
    ("core.notesRef", Nothing),
    ("core.packedGitLimit", Nothing),
    ("core.packedGitWindowSize", Nothing),
    ("core.packedRefsTimeout", Nothing),
    ("core.pager", Runs),
    ("core.precomposeUnicode", Nothing),
    ("core.preferSymlinkRefs", Nothing),
    ("core.preloadIndex", Nothing),
    ("core.protectHFS", Nothing),
    ("core.protectNTFS", Nothing),
    ("core.quotePath", Nothing),
    ("core.repositoryFormatVersion", Nothing),
    ("core.restrictinheritedhandles", Nothing),
    ("core.safecrlf", Nothing),
    ("core.sha1dcBackend", Nothing),
    ("core.sharedRepository", Nothing),
    ("core.sparseCheckout", Nothing),
    ("core.sparseCheckoutCone", Nothing),
    ("core.splitIndex", Nothing),
    ("core.sshCommand", Runs),
    ("core.symlinks", Nothing),
    ("core.trustctime", Nothing),
    ("core.unsetenvvars", Nothing),
    ("core.untrackedCache", Nothing),
    ("core.useReplaceRefs", Nothing),
    ("core.warnAmbiguousRefs", Nothing),
    ("core.whitespace", Nothing),
    ("core.worktree", OwnCheck("working_tree_elsewhere")),
    ("credential.helper", RunsIf(rules::not_a_plain_credential_helper)),
    ("credential.interactive", Nothing),
    ("credential.protectProtocol", Nothing),
    ("credential.sanitizePrompt", Nothing),
    ("credential.useHttpPath", Nothing),
    ("credential.username", Nothing),
    ("credentialCache.ignoreSIGHUP", Nothing),
    ("credentialStore.lockTimeoutMS", Nothing),
    ("diff.*.binary", Nothing),
    ("diff.*.cachetextconv", Nothing),
    ("diff.*.command", Runs),
    ("diff.*.textconv", Runs),
    ("diff.*.trustExitCode", Nothing),
    ("diff.*.wordRegex", Nothing),
    ("diff.*.xfuncname", Nothing),
    ("diff.algorithm", Nothing),
    ("diff.autoRefreshIndex", Nothing),
    ("diff.colorMoved", Nothing),
    ("diff.colorMovedWS", Nothing),
    ("diff.context", Nothing),
    ("diff.dirstat", Nothing),
    ("diff.dstPrefix", Nothing),
    ("diff.external", Runs),
    ("diff.guitool", RunsIf(rules::not_a_tool_name)),
    ("diff.ignoreSubmodules", Nothing),
    ("diff.indentHeuristic", Nothing),
    ("diff.interHunkContext", Nothing),
    ("diff.mnemonicPrefix", Nothing),
    ("diff.noPrefix", Nothing),
    ("diff.orderFile", Nothing),
    ("diff.relative", Nothing),
    ("diff.renameLimit", Nothing),
    ("diff.renames", Nothing),
    ("diff.srcPrefix", Nothing),
    ("diff.statGraphWidth", Nothing),
    ("diff.statNameWidth", Nothing),
    ("diff.submodule", Nothing),
    ("diff.suppressBlankEmpty", Nothing),
    ("diff.tool", RunsIf(rules::not_a_tool_name)),
    ("diff.trustExitCode", Nothing),
    ("diff.wordRegex", Nothing),
    ("diff.wsErrorHighlight", Nothing),
    ("difftool.*.cmd", Runs),
    ("difftool.*.path", Runs),
    ("difftool.guiDefault", Nothing),
    ("difftool.prompt", Nothing),
    ("difftool.trustExitCode", Nothing),
    ("extensions.*", Nothing),
    ("extensions.objectFormat", Nothing),
    ("fastimport.unpackLimit", Nothing),
    ("feature.*", Nothing),
    ("feature.experimental", Nothing),
    ("feature.manyFiles", Nothing),
    ("fetch.all", Nothing),
    ("fetch.bundleCreationToken", Nothing),
    ("fetch.bundleURI", Nothing),
    ("fetch.followRemoteHEAD", Nothing),
    ("fetch.fsck.*", Nothing),
    ("fetch.fsckObjects", Nothing),
    ("fetch.negotiationAlgorithm", Nothing),
    ("fetch.output", Nothing),
    ("fetch.parallel", Nothing),
    ("fetch.prune", Nothing),
    ("fetch.pruneTags", Nothing),
    ("fetch.recurseSubmodules", Nothing),
    ("fetch.showForcedUpdates", Nothing),
    ("fetch.unpackLimit", Nothing),
    ("fetch.writeCommitGraph", Nothing),
    ("filter.*.clean", RunsIf(rules::not_git_lfs_filter)),
    ("filter.*.smudge", RunsIf(rules::not_git_lfs_filter)),
    ("format.attach", Nothing),
    ("format.cc", Nothing),
    ("format.commitListFormat", Nothing),
    ("format.coverFromDescription", Nothing),
    ("format.coverLetter", Nothing),
    ("format.encodeEmailHeaders", Nothing),
    ("format.filenameMaxLength", Nothing),
    ("format.forceInBodyFrom", Nothing),
    ("format.from", Nothing),
    ("format.headers", Nothing),
    ("format.mboxrd", Nothing),
    ("format.noprefix", Nothing),
    ("format.notes", Nothing),
    ("format.numbered", Nothing),
    ("format.outputDirectory", Nothing),
    ("format.pretty", Nothing),
    ("format.signature", Nothing),
    ("format.signatureFile", Nothing),
    ("format.signOff", Nothing),
    ("format.subjectPrefix", Nothing),
    ("format.suffix", Nothing),
    ("format.thread", Nothing),
    ("format.to", Nothing),
    ("format.useAutoBase", Nothing),
    ("fsck.*", Nothing),
    ("fsmonitor.allowRemote", Nothing),
    ("fsmonitor.socketDir", Nothing),
    ("gc.*.reflogExpire", Nothing),
    ("gc.*.reflogExpireUnreachable", Nothing),
    ("gc.aggressiveDepth", Nothing),
    ("gc.aggressiveWindow", Nothing),
    ("gc.auto", Nothing),
    ("gc.autoDetach", Nothing),
    ("gc.autoPackLimit", Nothing),
    ("gc.bigPackThreshold", Nothing),
    ("gc.cruftPacks", Nothing),
    ("gc.logExpiry", Nothing),
    ("gc.maxCruftSize", Nothing),
    ("gc.packRefs", Nothing),
    ("gc.pruneExpire", Nothing),
    ("gc.recentObjectsHook", Runs),
    ("gc.reflogExpire", Nothing),
    ("gc.reflogExpireUnreachable", Nothing),
    ("gc.repackFilter", Nothing),
    ("gc.repackFilterTo", Nothing),
    ("gc.rerereResolved", Nothing),
    ("gc.rerereUnresolved", Nothing),
    ("gc.worktreePruneExpire", Nothing),
    ("gc.writeCommitGraph", Nothing),
    ("gitcvs.allBinary", Nothing),
    ("gitcvs.commitMsgAnnotation", Nothing),
    ("gitcvs.dbDriver", Nothing),
    ("gitcvs.dbName", Nothing),
    ("gitcvs.dbPass", Nothing),
    ("gitcvs.dbTableNamePrefix", Nothing),
    ("gitcvs.dbUser", Nothing),
    ("gitcvs.enabled", Nothing),
    ("gitcvs.logFile", Nothing),
    ("gitcvs.usecrlfattr", Nothing),
    ("gitweb.avatar", Nothing),
    ("gitweb.blame", Nothing),
    ("gitweb.category", Nothing),
    ("gitweb.description", Nothing),
    ("gitweb.grep", Nothing),
    ("gitweb.highlight", Nothing),
    ("gitweb.owner", Nothing),
    ("gitweb.patches", Nothing),
    ("gitweb.pickaxe", Nothing),
    ("gitweb.remote_heads", Nothing),
    ("gitweb.showSizes", Nothing),
    ("gitweb.snapshot", Nothing),
    ("gitweb.url", Nothing),
    ("gpg.*.program", Runs),
    ("gpg.format", Nothing),
    ("gpg.minTrustLevel", Nothing),
    ("gpg.program", Runs),
    ("gpg.ssh.allowedSignersFile", Nothing),
    ("gpg.ssh.defaultKeyCommand", Runs),
    ("gpg.ssh.revocationFile", Nothing),
    ("grep.column", Nothing),
    ("grep.extendedRegexp", Nothing),
    ("grep.fallbackToNoIndex", Nothing),
    ("grep.fullName", Nothing),
    ("grep.lineNumber", Nothing),
    ("grep.patternType", Nothing),
    ("grep.threads", Nothing),
    ("gui.blamehistoryctx", Nothing),
    ("gui.commitMsgWidth", Nothing),
    ("gui.copyBlameThreshold", Nothing),
    ("gui.diffContext", Nothing),
    ("gui.displayUntracked", Nothing),
    ("gui.encoding", Nothing),
    ("gui.fastCopyBlame", Nothing),
    ("gui.GCWarning", Nothing),
    ("gui.matchTrackingBranch", Nothing),
    ("gui.newBranchTemplate", Nothing),
    ("gui.pruneDuringFetch", Nothing),
    ("gui.spellingDictionary", Nothing),
    ("gui.trustmtime", Nothing),
    ("guitool.*.argPrompt", Nothing),
    ("guitool.*.cmd", Runs),
    ("guitool.*.confirm", Nothing),
    ("guitool.*.needsFile", Nothing),
    ("guitool.*.noConsole", Nothing),
    ("guitool.*.noRescan", Nothing),
    ("guitool.*.prompt", Nothing),
    ("guitool.*.revPrompt", Nothing),
    ("guitool.*.revUnmerged", Nothing),
    ("guitool.*.title", Nothing),
    // a condition of `includeIf`, not a key.
    ("hasconfig:remote.*.url", Nothing),
    ("help.autoCorrect", RunsIf(rules::autocorrect_runs_the_suggestion)),
    ("help.browser", Nothing),
    ("help.format", Nothing),
    ("help.htmlPath", Nothing),
    ("hook.*.command", Runs),
    ("hook.*.enabled", OwnCheck("hooks_set_off_here")),
    ("hook.*.event", OwnCheck("hooks_set_off_here")),
    ("hook.*.jobs", Nothing),
    ("hook.*.parallel", Nothing),
    ("hook.jobs", Nothing),
    // A file the repository chose, which git rewrites as its cookie jar with
    // `http.saveCookies` (the user's own setting may turn it on): `~/.gitconfig`, a hook.
    ("http.cookieFile", Runs),
    ("http.curloptResolve", Nothing),
    ("http.delegation", Nothing),
    ("http.emptyAuth", Nothing),
    ("http.extraHeader", Nothing),
    ("http.followRedirects", Nothing),
    ("http.keepAliveCount", Nothing),
    ("http.keepAliveIdle", Nothing),
    ("http.keepAliveInterval", Nothing),
    ("http.lowSpeedLimit", Nothing),
    ("http.lowSpeedTime", Nothing),
    ("http.maxRequests", Nothing),
    ("http.maxRetries", Nothing),
    ("http.maxRetryTime", Nothing),
    ("http.minSessions", Nothing),
    ("http.noEPSV", Nothing),
    ("http.pinnedPubkey", Nothing),
    ("http.postBuffer", Nothing),
    ("http.proactiveAuth", Nothing),
    ("http.proxy", Nothing),
    ("http.proxyAuthMethod", Nothing),
    ("http.proxySSLCAInfo", Nothing),
    ("http.proxySSLCert", Nothing),
    ("http.proxySSLCertPasswordProtected", Nothing),
    ("http.proxySSLKey", Nothing),
    ("http.retryAfter", Nothing),
    ("http.saveCookies", Nothing),
    ("http.schannelCheckRevoke", Nothing),
    ("http.schannelUseSSLCAInfo", Nothing),
    ("http.sslBackend", Nothing),
    ("http.sslCAInfo", Runs),
    ("http.sslCAPath", Runs),
    ("http.sslCert", Nothing),
    ("http.sslCertPasswordProtected", Nothing),
    ("http.sslCertType", Nothing),
    ("http.sslCipherList", Nothing),
    ("http.sslKey", Nothing),
    ("http.sslKeyType", Nothing),
    ("http.sslTry", Nothing),
    ("http.sslVerify", RunsIf(rules::a_false_boolean)),
    ("http.sslVersion", Nothing),
    ("http.userAgent", Nothing),
    ("http.version", Nothing),
    ("i18n.commitEncoding", Nothing),
    ("i18n.logOutputEncoding", Nothing),
    ("imap.authMethod", Nothing),
    ("imap.folder", Nothing),
    ("imap.host", Nothing),
    ("imap.pass", Nothing),
    ("imap.port", Nothing),
    ("imap.preformattedHTML", Nothing),
    ("imap.sslverify", Nothing),
    ("imap.tunnel", Runs),
    ("imap.user", Nothing),
    // The file named can change after the question: a tracked file on a pull or a checkout, a
    // condition (`onbranch:`) that holds only on another branch, whose file the listing leaves
    // out, a file inside the Git folder that git itself writes (`MERGE_MSG`: a commit's message) or
    // that is a link to the working tree.
    ("include.path", Runs),
    ("includeIf.*.path", Runs),
    ("index.maxPathLen", Nothing),
    ("index.recordEndOfIndexEntries", Nothing),
    ("index.recordOffsetTable", Nothing),
    ("index.skipHash", Nothing),
    ("index.sparse", Nothing),
    ("index.threads", Nothing),
    ("index.version", Nothing),
    ("init.defaultBranch", Nothing),
    ("init.defaultObjectFormat", Nothing),
    ("init.defaultRefFormat", Nothing),
    ("init.defaultSubmodulePathConfig", Nothing),
    ("init.templateDir", Runs),
    ("instaweb.browser", Nothing),
    ("instaweb.httpd", Runs),
    ("instaweb.local", Nothing),
    ("instaweb.modulePath", Runs),
    ("instaweb.port", Nothing),
    ("interactive.diffFilter", Runs),
    ("interactive.singleKey", Nothing),
    ("log.abbrevCommit", Nothing),
    ("log.date", Nothing),
    ("log.decorate", Nothing),
    ("log.diffMerges", Nothing),
    ("log.excludeDecoration", Nothing),
    ("log.follow", Nothing),
    ("log.graphColors", Nothing),
    ("log.graphIndent", Nothing),
    ("log.initialDecorationSet", Nothing),
    ("log.mailmap", Nothing),
    ("log.showRoot", Nothing),
    ("log.showSignature", Nothing),
    ("lsrefs.unborn", Nothing),
    ("mailinfo.scissors", Nothing),
    ("mailmap.blob", Nothing),
    ("mailmap.file", Nothing),
    ("maintenance.*.enabled", Nothing),
    ("maintenance.*.schedule", Nothing),
    ("maintenance.auto", Nothing),
    ("maintenance.autoDetach", Nothing),
    ("maintenance.commit-graph.auto", Nothing),
    ("maintenance.geometric-repack.auto", Nothing),
    ("maintenance.geometric-repack.splitFactor", Nothing),
    ("maintenance.incremental-repack.auto", Nothing),
    ("maintenance.loose-objects.auto", Nothing),
    ("maintenance.loose-objects.batchSize", Nothing),
    ("maintenance.reflog-expire.auto", Nothing),
    ("maintenance.rerere-gc.auto", Nothing),
    ("maintenance.strategy", Nothing),
    ("maintenance.worktree-prune.auto", Nothing),
    ("man.*.cmd", Runs),
    ("man.*.path", Runs),
    ("man.viewer", Nothing),
    ("merge.*.driver", Runs),
    ("merge.*.name", Nothing),
    ("merge.*.recursive", Nothing),
    ("merge.autoStash", Nothing),
    ("merge.branchdesc", Nothing),
    ("merge.conflictStyle", Nothing),
    ("merge.defaultToUpstream", Nothing),
    ("merge.directoryRenames", Nothing),
    ("merge.ff", Nothing),
    ("merge.guitool", RunsIf(rules::not_a_tool_name)),
    ("merge.log", Nothing),
    ("merge.renameLimit", Nothing),
    ("merge.renames", Nothing),
    ("merge.renormalize", Nothing),
    ("merge.stat", Nothing),
    ("merge.suppressDest", Nothing),
    ("merge.tool", RunsIf(rules::not_a_tool_name)),
    ("merge.verbosity", Nothing),
    ("merge.verifySignatures", Nothing),
    ("mergetool.*.cmd", Runs),
    ("mergetool.*.hideResolved", Nothing),
    ("mergetool.*.layout", Nothing),
    ("mergetool.*.path", Runs),
    ("mergetool.*.trustExitCode", Nothing),
    ("mergetool.guiDefault", Nothing),
    ("mergetool.hideResolved", Nothing),
    ("mergetool.keepBackup", Nothing),
    ("mergetool.keepTemporaries", Nothing),
    ("mergetool.meld.hasOutput", Nothing),
    ("mergetool.meld.useAutoMerge", Nothing),
    ("mergetool.prompt", Nothing),
    ("mergetool.writeToTemp", Nothing),
    ("notes.*.mergeStrategy", Nothing),
    ("notes.displayRef", Nothing),
    ("notes.mergeStrategy", Nothing),
    ("notes.rewrite.*", Nothing),
    ("notes.rewriteMode", Nothing),
    ("notes.rewriteRef", Nothing),
    ("pack.allowPackReuse", Nothing),
    ("pack.compression", Nothing),
    ("pack.deltaCacheLimit", Nothing),
    ("pack.deltaCacheSize", Nothing),
    ("pack.depth", Nothing),
    ("pack.indexVersion", Nothing),
    ("pack.island", Nothing),
    ("pack.islandCore", Nothing),
    ("pack.packSizeLimit", Nothing),
    ("pack.preferBitmapTips", Nothing),
    ("pack.readReverseIndex", Nothing),
    ("pack.threads", Nothing),
    ("pack.useBitmapBoundaryTraversal", Nothing),
    ("pack.useBitmaps", Nothing),
    ("pack.usePathWalk", Nothing),
    ("pack.useSparse", Nothing),
    ("pack.window", Nothing),
    ("pack.windowMemory", Nothing),
    ("pack.writeBitmapHashCache", Nothing),
    ("pack.writeBitmapLookupTable", Nothing),
    ("pack.writeReverseIndex", Nothing),
    ("pager.*", RunsIf(rules::not_a_boolean)),
    ("pretty.*", Nothing),
    ("promisor.acceptFromServer", Nothing),
    ("promisor.acceptFromServerUrl", Nothing),
    ("promisor.advertise", Nothing),
    ("promisor.checkFields", Nothing),
    ("promisor.quiet", Nothing),
    ("promisor.sendFields", Nothing),
    ("promisor.storeFields", Nothing),
    ("protocol.*.allow", RunsIf(rules::lets_ext_run)),
    ("protocol.allow", RunsIf(rules::lets_ext_run)),
    ("protocol.version", Nothing),
    ("pull.autoStash", Nothing),
    ("pull.ff", Nothing),
    ("pull.octopus", Nothing),
    ("pull.rebase", Nothing),
    ("pull.twohead", OwnCheck("started_by_a_strategy")),
    ("push.autoSetupRemote", Nothing),
    ("push.default", Nothing),
    ("push.followTags", Nothing),
    ("push.gpgSign", Nothing),
    ("push.negotiate", Nothing),
    ("push.pushOption", Nothing),
    ("push.recurseSubmodules", Nothing),
    ("push.useBitmaps", Nothing),
    ("push.useForceIfIncludes", Nothing),
    ("rebase.abbreviateCommands", Nothing),
    ("rebase.autoSquash", Nothing),
    ("rebase.autoStash", Nothing),
    ("rebase.backend", Nothing),
    ("rebase.forkPoint", Nothing),
    ("rebase.instructionFormat", Nothing),
    ("rebase.maxLabelLength", Nothing),
    ("rebase.missingCommitsCheck", Nothing),
    ("rebase.rebaseMerges", Nothing),
    ("rebase.rescheduleFailedExec", Nothing),
    ("rebase.stat", Nothing),
    ("rebase.updateRefs", Nothing),
    ("receive.advertiseAtomic", Nothing),
    ("receive.advertisePushOptions", Nothing),
    ("receive.autogc", Nothing),
    ("receive.certNonceSeed", Nothing),
    ("receive.certNonceSlop", Nothing),
    ("receive.denyCurrentBranch", Nothing),
    ("receive.denyDeleteCurrent", Nothing),
    ("receive.denyDeletes", Nothing),
    ("receive.denyNonFastForwards", Nothing),
    ("receive.fsck.*", Nothing),
    ("receive.fsckObjects", Nothing),
    ("receive.hideRefs", Nothing),
    ("receive.keepAlive", Nothing),
    ("receive.maxInputSize", Nothing),
    ("receive.procReceiveRefs", Nothing),
    ("receive.shallowUpdate", Nothing),
    ("receive.unpackLimit", Nothing),
    ("receive.updateServerInfo", Nothing),
    ("reftable.blockSize", Nothing),
    ("reftable.geometricFactor", Nothing),
    ("reftable.indexObjects", Nothing),
    ("reftable.lockTimeout", Nothing),
    ("reftable.restartInterval", Nothing),
    ("remote.*.advertisedAs", Nothing),
    ("remote.*.fetch", Nothing),
    ("remote.*.followRemoteHEAD", Nothing),
    ("remote.*.mirror", Nothing),
    ("remote.*.negotiationInclude", Nothing),
    ("remote.*.negotiationRestrict", Nothing),
    ("remote.*.partialclonefilter", Nothing),
    ("remote.*.promisor", Nothing),
    ("remote.*.proxy", Nothing),
    ("remote.*.proxyAuthMethod", Nothing),
    ("remote.*.prune", Nothing),
    ("remote.*.pruneTags", Nothing),
    ("remote.*.push", Nothing),
    ("remote.*.pushurl", RunsIf(rules::a_remote_that_runs_something)),
    ("remote.*.receivepack", Runs),
    ("remote.*.serverOption", Nothing),
    ("remote.*.skipDefaultUpdate", Nothing),
    ("remote.*.skipFetchAll", Nothing),
    ("remote.*.tagOpt", Nothing),
    ("remote.*.uploadpack", Runs),
    ("remote.*.url", RunsIf(rules::a_remote_that_runs_something)),
    ("remote.*.vcs", RunsIf(rules::not_a_plain_name)),
    ("remote.pushDefault", RunsIf(rules::a_push_destination_that_runs_something)),
    ("remotes.*", Nothing),
    ("repack.cruftDepth", Nothing),
    ("repack.cruftThreads", Nothing),
    ("repack.cruftWindow", Nothing),
    ("repack.cruftWindowMemory", Nothing),
    ("repack.midxMustContainCruft", Nothing),
    ("repack.midxNewLayerThreshold", Nothing),
    ("repack.midxSplitFactor", Nothing),
    ("repack.packKeptObjects", Nothing),
    ("repack.updateServerInfo", Nothing),
    ("repack.useDeltaBaseOffset", Nothing),
    ("repack.useDeltaIslands", Nothing),
    ("repack.writeBitmaps", Nothing),
    ("replay.refAction", Nothing),
    ("rerere.autoUpdate", Nothing),
    ("rerere.enabled", Nothing),
    ("reset.quiet", Nothing),
    ("revert.reference", Nothing),
    // git reads it only from the user's and the system's settings.
    ("safe.bareRepository", Nothing),
    // git reads it only from the user's and the system's settings.
    ("safe.directory", Nothing),
    ("sendemail.aliasesFile", Nothing),
    ("sendemail.aliasFileType", Nothing),
    ("sendemail.annotate", Nothing),
    ("sendemail.bcc", Nothing),
    ("sendemail.cc", Nothing),
    ("sendemail.ccCmd", Runs),
    ("sendemail.chainReplyTo", Nothing),
    ("sendemail.confirm", Nothing),
    ("sendemail.envelopeSender", Nothing),
    ("sendemail.forbidSendmailVariables", Nothing),
    ("sendemail.from", Nothing),
    ("sendemail.headerCmd", Runs),
    ("sendemail.identity", Nothing),
    ("sendemail.imapSentFolder", Nothing),
    ("sendemail.mailmap", Nothing),
    ("sendemail.mailmap.blob", Nothing),
    ("sendemail.mailmap.file", Nothing),
    ("sendemail.multiEdit", Nothing),
    ("sendemail.outlookidfix", Nothing),
    ("sendemail.signedOffByCc", Nothing),
    ("sendemail.smtpBatchSize", Nothing),
    ("sendemail.smtpDomain", Nothing),
    ("sendemail.smtpEncryption", Nothing),
    ("sendemail.smtpPass", Nothing),
    ("sendemail.smtpReloginDelay", Nothing),
    ("sendemail.smtpServer", RunsIf(rules::a_path)),
    ("sendemail.smtpServerOption", Nothing),
    ("sendemail.smtpServerPort", Nothing),
    ("sendemail.smtpSSLCertPath", Nothing),
    ("sendemail.smtpSSLClientCert", Nothing),
    ("sendemail.smtpSSLClientKey", Nothing),
    ("sendemail.smtpUser", Nothing),
    ("sendemail.suppressCc", Nothing),
    ("sendemail.suppressFrom", Nothing),
    ("sendemail.thread", Nothing),
    ("sendemail.to", Nothing),
    ("sendemail.toCmd", Runs),
    ("sendemail.transferEncoding", Nothing),
    ("sendemail.useImapOnly", Nothing),
    ("sendemail.validate", Nothing),
    ("sendemail.xmailer", Nothing),
    ("sequence.editor", Runs),
    ("showBranch.default", Nothing),
    ("sideband.allowControlCharacters", Nothing),
    ("sparse.expectFilesOutsideOfPatterns", Nothing),
    ("splitIndex.maxPercentChange", Nothing),
    ("splitIndex.sharedIndexExpire", Nothing),
    ("ssh.variant", Nothing),
    ("stash.index", Nothing),
    ("stash.showIncludeUntracked", Nothing),
    ("stash.showPatch", Nothing),
    ("stash.showStat", Nothing),
    ("stash.useBuiltin", Nothing),
    ("status.aheadBehind", Nothing),
    ("status.branch", Nothing),
    ("status.compareBranches", Nothing),
    ("status.displayCommentPrefix", Nothing),
    ("status.relativePaths", Nothing),
    ("status.renameLimit", Nothing),
    ("status.renames", Nothing),
    ("status.short", Nothing),
    ("status.showStash", Nothing),
    ("status.showUntrackedFiles", Nothing),
    ("status.submoduleSummary", Nothing),
    ("submodule.*.active", Nothing),
    ("submodule.*.branch", Nothing),
    ("submodule.*.fetchRecurseSubmodules", Nothing),
    ("submodule.*.gitdir", RunsIf(rules::outside_git_modules)),
    ("submodule.*.ignore", Nothing),
    ("submodule.*.update", RunsIf(rules::a_shell_command)),
    ("submodule.*.url", RunsIf(rules::reads_as_an_option)),
    ("submodule.active", Nothing),
    ("submodule.alternateErrorStrategy", Nothing),
    ("submodule.alternateLocation", Nothing),
    ("submodule.fetchJobs", Nothing),
    ("submodule.propagateBranches", Nothing),
    ("submodule.recurse", Nothing),
    ("tag.forceSignAnnotated", Nothing),
    ("tag.gpgSign", Nothing),
    ("tag.sort", Nothing),
    ("tar.umask", Nothing),
    ("trace2.configParams", Nothing),
    ("trace2.destinationDebug", Nothing),
    ("trace2.envVars", Nothing),
    ("trace2.eventBrief", Nothing),
    ("trace2.eventNesting", Nothing),
    ("trace2.eventTarget", Nothing),
    ("trace2.maxFiles", Nothing),
    ("trace2.normalBrief", Nothing),
    ("trace2.normalTarget", Nothing),
    ("trace2.perfBrief", Nothing),
    ("trace2.perfTarget", Nothing),
    ("trailer.*.cmd", Runs),
    ("trailer.*.command", Runs),
    ("trailer.*.ifexists", Nothing),
    ("trailer.*.ifmissing", Nothing),
    ("trailer.*.key", Nothing),
    ("trailer.*.where", Nothing),
    ("trailer.ifexists", Nothing),
    ("trailer.ifmissing", Nothing),
    ("trailer.separators", Nothing),
    ("trailer.where", Nothing),
    ("transfer.advertiseObjectInfo", Nothing),
    ("transfer.advertiseSID", Nothing),
    ("transfer.bundleURI", Nothing),
    ("transfer.credentialsInUrl", Nothing),
    ("transfer.fsckObjects", Nothing),
    ("transfer.hideRefs", Nothing),
    ("transfer.unpackLimit", Nothing),
    ("uploadarchive.allowUnreachable", Nothing),
    ("uploadpack.allowAnySHA1InWant", Nothing),
    ("uploadpack.allowFilter", Nothing),
    ("uploadpack.allowReachableSHA1InWant", Nothing),
    ("uploadpack.allowRefInWant", Nothing),
    ("uploadpack.allowTipSHA1InWant", Nothing),
    ("uploadpack.hideRefs", Nothing),
    ("uploadpack.keepAlive", Nothing),
    // git reads it only from the user's and the system's settings.
    ("uploadpack.packObjectsHook", Nothing),
    ("uploadpackfilter.*.allow", Nothing),
    ("uploadpackfilter.allow", Nothing),
    ("uploadpackfilter.tree.maxDepth", Nothing),
    ("url.*.insteadOf", RunsIf(rules::rewrites_to_something_that_runs)),
    ("url.*.pushInsteadOf", RunsIf(rules::rewrites_to_something_that_runs)),
    ("user.email", Nothing),
    ("user.name", Nothing),
    ("user.signingKey", Nothing),
    ("user.useConfigOnly", Nothing),
    ("versionsort.suffix", Nothing),
    ("web.browser", Nothing),
    ("worktree.guessRemote", Nothing),
    ("worktree.useRelativePaths", Nothing),
];

/// git's own keys that `git help --config` does not print: documented in gitattributes(5),
/// git-archive(1), git-send-email(1), or kept wider than git's list to stay on the safe side.
#[rustfmt::skip]
const NOT_LISTED_BY_GIT: &[(&str, Class)] = &[
    // gitattributes(5): the long-running filter, run on `git status` as `clean` and `smudge`.
    ("filter.*.process", RunsIf(rules::not_git_lfs_filter)),
    ("filter.*.required", Nothing),
    // git-archive(1).
    ("tar.*.command", Runs),
    ("tar.*.remote", Nothing),
    // git-send-email(1).
    ("sendemail.sendmailCmd", Runs),
    // Wider than `gpg.ssh.defaultKeyCommand`, as CtrlGit always counted it.
    ("gpg.*.defaultKeyCommand", Runs),
    // Any key of an alias written as a section, as CtrlGit always counted it.
    ("alias.*.*", WhenCalled(rules::git_calls_the_alias)),
];

/// Git for Windows' own keys, which its `git help --config` prints and git's does not. None
/// runs anything. Kept from its documentation by hand: the test of the table, run on Windows,
/// names any other.
#[rustfmt::skip]
const GIT_FOR_WINDOWS: &[(&str, Class)] = &[
    ("core.fscache", Nothing),
    ("core.fscacheThreads", Nothing),
    ("core.longpaths", Nothing),
    ("core.useBuiltinFSMonitor", Nothing),
    ("core.WSLCompat", Nothing),
    // Git for Windows 2.56: a yes or no, a number of paths for `git repo structure`, and the
    // `survey.*` settings `git survey` reads no more. Turned on, `http.allowNTLMAuth` gives the
    // logged-on Windows user's NTLM answer to the server the repository names (with
    // `http.emptyAuth`, on the background fetch): the user's credentials to whoever answers, as
    // `http.sslVerify=false` (Windows verification of 2026-12-02).
    ("http.allowNTLMAuth", RunsIf(rules::not_a_false_boolean)),
    ("http.sslAutoClientCert", Nothing),
    ("repo.structure.*", Nothing),
    ("sendpack.sideband", Nothing),
    ("survey.*", Nothing),
    ("windows.appendAtomically", Nothing),
];

/// Git LFS's keys (git-lfs-config(5), as of 2026-11-30). It reads the repository's own settings,
/// and from the `.lfsconfig` file in the working tree only a few keys, none of which runs
/// anything (`lfs.url`, `lfs.pushurl`, `lfs.*.access`, `lfs.fetchinclude`, ...).
#[rustfmt::skip]
const GIT_LFS: &[(&str, Class)] = &[
    // An extension's `clean` and `smudge` run around Git LFS's own filter, so on `git status`
    // too; a custom transfer agent's `path` runs on a fetch or a push. Wider than those keys
    // (`lfs.<anything>.path`), as CtrlGit always counted them.
    ("lfs.*.clean", Runs),
    ("lfs.*.smudge", Runs),
    ("lfs.*.path", Runs),
    // Given to the shell with the agent's path: a repository can make the user's own agent run
    // a command of its own.
    ("lfs.customtransfer.*.args", RunsIf(rules::the_shell_would_run_something)),
    ("lfs.customtransfer.*.concurrent", Nothing),
    ("lfs.customtransfer.*.direction", Nothing),
    // Names an agent whose path is set elsewhere (the user's, or a row above).
    ("lfs.standalonetransferagent", Nothing),
    ("lfs.*.access", Nothing),
    ("lfs.*.activitytimeout", Nothing),
    ("lfs.*.contenttype", Nothing),
    ("lfs.*.locksverify", Nothing),
    ("lfs.*.sshtransfer", Nothing),
    ("lfs.activitytimeout", Nothing),
    ("lfs.allowincompletepush", Nothing),
    ("lfs.basictransfersonly", Nothing),
    ("lfs.cachecredentials", Nothing),
    ("lfs.concurrenttransfers", Nothing),
    ("lfs.defaulttokenttl", Nothing),
    ("lfs.dialtimeout", Nothing),
    ("lfs.extension.*.priority", Nothing),
    ("lfs.fetchexclude", Nothing),
    ("lfs.fetchinclude", Nothing),
    ("lfs.fetchrecentalways", Nothing),
    ("lfs.fetchrecentcommitsdays", Nothing),
    ("lfs.fetchrecentrefsdays", Nothing),
    ("lfs.fetchrecentremoterefs", Nothing),
    ("lfs.forceprogress", Nothing),
    ("lfs.gitprotocol", Nothing),
    ("lfs.keepalive", Nothing),
    ("lfs.largefilewarning", Nothing),
    ("lfs.lockignoredfiles", Nothing),
    ("lfs.locksverify", Nothing),
    ("lfs.pathFilterCacheSize", Nothing),
    ("lfs.pruneoffsetdays", Nothing),
    ("lfs.pruneremotetocheck", Nothing),
    ("lfs.pruneverifyremotealways", Nothing),
    ("lfs.pruneverifyunreachablealways", Nothing),
    ("lfs.pushurl", Nothing),
    ("lfs.remote.autodetect", Nothing),
    ("lfs.remote.searchall", Nothing),
    ("lfs.repositoryformatversion", Nothing),
    ("lfs.setlockablereadonly", Nothing),
    ("lfs.skipdownloaderrors", Nothing),
    ("lfs.ssh.automultiplex", Nothing),
    ("lfs.ssh.retries", Nothing),
    ("lfs.sshtransfer", Nothing),
    // Where Git LFS keeps the objects: it writes there, runs nothing.
    ("lfs.storage", Nothing),
    ("lfs.tlstimeout", Nothing),
    ("lfs.transfer.*.httpDownloadEncoding", Nothing),
    ("lfs.transfer.batchSize", Nothing),
    ("lfs.transfer.enablehrefrewrite", Nothing),
    ("lfs.transfer.httpDownloadEncoding", Nothing),
    ("lfs.transfer.maxRetryTime", Nothing),
    ("lfs.transfer.maxretries", Nothing),
    ("lfs.transfer.maxretrydelay", Nothing),
    ("lfs.transfer.maxverifies", Nothing),
    ("lfs.tustransfers", Nothing),
    ("lfs.url", Nothing),
    ("remote.*.lfspushurl", Nothing),
    ("remote.*.lfsurl", Nothing),
    ("remote.lfsdefault", Nothing),
    ("remote.lfspushdefault", Nothing),
];

/// Git Credential Manager's keys (its `docs/configuration.md`, as of 2026-11-30), each also read
/// as `credential.<url>.<key>`. None names a program; the folders of its plain-text and
/// encrypted stores, and the options of git's credential cache, are counted as
/// `credential.helper = store --file=<file>` is: the user's credentials would go to a file or a
/// socket the repository chose.
#[rustfmt::skip]
const GIT_CREDENTIAL_MANAGER: &[(&str, Class)] = &[
    ("credential.allowUnsafeRemotes", Nothing),
    ("credential.allowWindowsAuth", Nothing),
    ("credential.authority", Nothing),
    ("credential.autoDetectTimeout", Nothing),
    ("credential.azreposCredentialType", Nothing),
    ("credential.azreposManagedIdentity", Nothing),
    ("credential.azreposServicePrincipal", Nothing),
    ("credential.azreposServicePrincipalCertificateSendX5C", Nothing),
    ("credential.azreposServicePrincipalCertificateThumbprint", Nothing),
    ("credential.azreposServicePrincipalSecret", Nothing),
    ("credential.azreposUseLegacyClientId", Nothing),
    ("credential.azreposUseMicrosoftSharedCache", Nothing),
    ("credential.azreposWorkloadFederation", Nothing),
    ("credential.azreposWorkloadFederationAssertion", Nothing),
    ("credential.azreposWorkloadFederationAudience", Nothing),
    ("credential.azreposWorkloadFederationClientId", Nothing),
    ("credential.azreposWorkloadFederationManagedIdentity", Nothing),
    ("credential.azreposWorkloadFederationTenantId", Nothing),
    ("credential.bitbucketAlwaysRefreshCredentials", Nothing),
    ("credential.bitbucketAuthModes", Nothing),
    ("credential.bitbucketDataCenterOAuthClientId", Nothing),
    ("credential.bitbucketDataCenterOAuthClientSecret", Nothing),
    ("credential.bitbucketValidateStoredCredentials", Nothing),
    ("credential.cacheOptions", RunsIf(rules::cache_options_beyond_a_timeout)),
    // Older versions' helpers for the sign-in windows, by path: not in today's documentation,
    // counted as they would start a program the repository named.
    ("credential.bitbucketHelper", Runs),
    ("credential.gitHubHelper", Runs),
    ("credential.gitLabHelper", Runs),
    ("credential.credentialStore", Nothing),
    ("credential.debug", Nothing),
    ("credential.dpapiStorePath", Runs),
    ("credential.gitHubAccountFiltering", Nothing),
    ("credential.gitHubAuthModes", Nothing),
    ("credential.gitLabAuthModes", Nothing),
    ("credential.gpgPassStorePath", Runs),
    ("credential.guiPrompt", Nothing),
    ("credential.guiSoftwareRendering", Nothing),
    ("credential.httpProxy", Nothing),
    ("credential.httpsProxy", Nothing),
    ("credential.msauthFlow", Nothing),
    ("credential.msauthUseBroker", Nothing),
    ("credential.msauthUseDefaultAccount", Nothing),
    ("credential.namespace", Nothing),
    ("credential.plaintextStorePath", Runs),
    ("credential.provider", Nothing),
    // A log file the repository chose, which Git Credential Manager appends to (with
    // `traceSecrets`, the user's secrets too); `true` or `1` is its standard error.
    ("credential.trace", RunsIf(rules::not_a_boolean)),
    ("credential.traceMsAuth", Nothing),
    ("credential.traceSecrets", RunsIf(rules::not_a_false_boolean)),
];

/// All the rows.
fn tables() -> [&'static [(&'static str, Class)]; 5] {
    [
        GIT_KEYS,
        NOT_LISTED_BY_GIT,
        GIT_FOR_WINDOWS,
        GIT_LFS,
        GIT_CREDENTIAL_MANAGER,
    ]
}

/// A row's subsection.
#[derive(Debug, Clone, PartialEq)]
enum Subsection {
    /// The key has none.
    None,
    /// Any subsection that starts and ends with these (`*` is ("", "")), lower case.
    Like(String, String),
    /// Exactly this one, lower case (compared without case).
    Exactly(String),
}

struct Row {
    subsection: Subsection,
    /// Lower case; `None` for `*`.
    name: Option<String>,
    class: Class,
}

impl Row {
    fn parse(pattern: &str, class: Class) -> (String, Row) {
        let lower = pattern.to_ascii_lowercase();
        let (section, rest) = lower.split_once('.').unwrap_or((lower.as_str(), ""));
        let (subsection, name) = match rest.rsplit_once('.') {
            Some((subsection, name)) => (
                match subsection.split_once('*') {
                    Some((start, end)) => Subsection::Like(start.to_string(), end.to_string()),
                    None => Subsection::Exactly(subsection.to_string()),
                },
                name,
            ),
            None => (Subsection::None, rest),
        };
        let row = Row {
            subsection,
            name: (name != "*").then(|| name.to_string()),
            class,
        };
        (section.to_string(), row)
    }

    /// How precisely the row matches `subsection` (as written, `None` when the key has none;
    /// compared without case) and `name` (lower case): `None` when it does not. A subsection
    /// written empty (`[diff ""]`, the key `diff..textconv`) is a subsection: git runs its driver
    /// for the attribute `diff=` (counter-review of phase 1).
    fn precision(&self, subsection: Option<&str>, name: &str) -> Option<(bool, usize)> {
        if self.name.as_deref().is_some_and(|own| own != name) {
            return None;
        }
        let written = subsection.unwrap_or_default().as_bytes();
        let subsection_precision = match &self.subsection {
            Subsection::None if subsection.is_none() => usize::MAX,
            Subsection::Exactly(own)
                if subsection.is_some_and(|written| own.eq_ignore_ascii_case(written)) =>
            {
                usize::MAX - 1
            }
            Subsection::Like(start, end)
                if subsection.is_some()
                    && written.len() >= start.len() + end.len()
                    && written[..start.len()].eq_ignore_ascii_case(start.as_bytes())
                    && written[written.len() - end.len()..]
                        .eq_ignore_ascii_case(end.as_bytes()) =>
            {
                start.len() + end.len()
            }
            _ => return None,
        };
        Some((self.name.is_some(), subsection_precision))
    }
}

/// The rows of a section: by name, and those for any name (`advice.*`).
#[derive(Default)]
struct SectionRows {
    by_name: HashMap<String, Vec<Row>, BuildHasherDefault<Fnv>>,
    any_name: Vec<Row>,
}

/// FNV-1a: the keys are a few bytes long and the table is fixed, so a lookup costs a few
/// nanoseconds instead of SipHash's tens (the trust check asks once per setting of a repository
/// and of each of its submodules).
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// The rows by section, made once.
fn rows_by_section() -> &'static HashMap<String, SectionRows, BuildHasherDefault<Fnv>> {
    static ROWS: OnceLock<HashMap<String, SectionRows, BuildHasherDefault<Fnv>>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut by_section: HashMap<String, SectionRows, BuildHasherDefault<Fnv>> =
            HashMap::default();
        for (pattern, class) in tables().into_iter().flatten() {
            let (section, row) = Row::parse(pattern, *class);
            let rows = by_section.entry(section).or_default();
            match &row.name {
                Some(name) => rows.by_name.entry(name.clone()).or_default().push(row),
                None => rows.any_name.push(row),
            }
        }
        by_section
    })
}

/// The row for `section` (lower case), `subsection` and `name` (lower case), the most precise.
fn row_for(section: &str, subsection: Option<&str>, name: &str) -> Option<&'static Row> {
    let rows = rows_by_section().get(section)?;
    rows.by_name
        .get(name)
        .into_iter()
        .flatten()
        .chain(&rows.any_name)
        .filter_map(|row| row.precision(subsection, name).map(|p| (p, row)))
        .max_by_key(|(precision, _)| *precision)
        .map(|(_, row)| row)
}

/// The class of `key` as the table says it: `None` for a key no row names (it runs nothing).
fn class_of(section: &str, subsection: Option<&str>, name: &str) -> Option<Class> {
    row_for(section, subsection, name)
        .or_else(|| {
            (subsection.is_some() && SCOPED_SECTIONS.contains(&section))
                .then(|| row_for(section, None, name))
                .flatten()
        })
        .map(|row| row.class)
}

/// `key` split as git reads it: the section and the name are the first and last parts, the
/// subsection everything between them (it may hold dots: `credential.https://h.example.helper`).
/// The section and the name in lower case, the subsection as written: `None` when the key has
/// none, `Some("")` when it is written empty (`diff..textconv`).
fn split(key: &str) -> (Cow<'_, str>, Option<&str>, Cow<'_, str>) {
    let (section, rest) = key.split_once('.').unwrap_or((key, ""));
    let (subsection, name) = match rest.rsplit_once('.') {
        Some((subsection, name)) => (Some(subsection), name),
        None => (None, rest),
    };
    (lower_case(section), subsection, lower_case(name))
}

/// `text` in lower case, copied only when it is not already: git lists sections and names in
/// lower case, so the trust check's calls copy nothing.
fn lower_case(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(text.to_ascii_lowercase())
    } else {
        Cow::Borrowed(text)
    }
}

/// Whether git, Git LFS or Git Credential Manager runs a command because of the setting `key`
/// (`section.name` or `section.subsection.name`) set to `value` in a repository's own settings.
/// Keys judged by a check of their own ([`Class::OwnCheck`]) and aliases git does not call by
/// itself are not counted here.
#[cfg(test)]
pub(crate) fn runs_a_command(key: &str, value: &str) -> bool {
    runs_a_command_in(None, &[], key, value)
}

/// [`runs_a_command`] for a setting of the repository whose working tree is `working_tree`,
/// whose settings define the remotes `remotes`.
pub(crate) fn runs_a_command_in(
    working_tree: Option<&Path>,
    remotes: &[String],
    key: &str,
    value: &str,
) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let (section, subsection, name) = split(key);
    if SUBSECTION_READS_AS_AN_OPTION.contains(&section.as_ref())
        && subsection.is_some_and(|written| written.trim_start().starts_with('-'))
    {
        return true;
    }
    let lower_key = lower_case(key);
    let setting = Setting {
        section: &section,
        subsection: subsection.unwrap_or_default(),
        name: &name,
        key: &lower_key,
        value: trimmed,
        as_written: value,
        working_tree,
        remotes,
    };
    match class_of(&section, subsection, &name) {
        None | Some(Nothing | OwnCheck(_)) => false,
        Some(Runs) => true,
        Some(RunsIf(rule) | WhenCalled(rule)) => rule(&setting),
    }
}

/// Whether git, with `help.autoCorrect` set to `value`, runs the command it guesses for one it
/// does not know: with `1`, `true`, `on`, `yes`, `immediate` or any number but 0 (deciseconds to
/// wait; a negative one meant "now" in older versions); not with `0`, `false`, `off`, `no`,
/// `show`, `never`, nor `prompt` (git asks on a terminal, which CtrlGit's git has not), nor an
/// empty value. The trust check asks it of the repository's own value and of the effective one,
/// whatever its scope (code review 2026-12-01, A1).
pub(crate) fn autocorrect_runs_the_guess(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty()
        || ["0", "false", "off", "no", "show", "never", "prompt"]
            .iter()
            .any(|word| value.eq_ignore_ascii_case(word))
    {
        return false;
    }
    value.parse::<i64>() != Ok(0)
}

/// Whether the table classifies `key`, written as `git help --config` prints it with its
/// placeholders as `*` (`diff.*.textconv`, `credential.*.*`): the test that the table covers the
/// git installed asks it.
pub fn is_classified(key: &str) -> bool {
    let (section, subsection, name) = split(key);
    // `credential.<url>.*`: every key of the section, applying to one URL.
    if subsection == Some("*") && name == "*" && SCOPED_SECTIONS.contains(&section.as_ref()) {
        return true;
    }
    class_of(&section, subsection, &name).is_some()
}

/// The rules of [`Class::RunsIf`] and [`Class::WhenCalled`].
mod rules {
    use super::Setting;

    /// git reads the value as a boolean, or else as a command (`core.fsmonitor`, `pager.<cmd>`).
    pub(super) fn not_a_boolean(setting: &Setting<'_>) -> bool {
        !["true", "false", "yes", "no", "on", "off", "1", "0"]
            .iter()
            .any(|word| setting.value.eq_ignore_ascii_case(word))
    }

    /// `help.autoCorrect`: git runs the command it guesses for one it does not know (`git
    /// remote-<name>` for a URL `<name>::…`, `git credential-<name>`), and the repository's own
    /// aliases are among the guesses (counter-review of phase 1: a fetch ran an alias
    /// `xemote-foo`). It runs with `1`, `true`, `on`, `yes`, `immediate` or any number but 0
    /// (deciseconds to wait; a negative one meant "now" in older versions); not with `0`,
    /// `false`, `off`, `no`, `show`, `never`, nor `prompt` (git asks on a terminal, which
    /// CtrlGit's git has not).
    pub(super) fn autocorrect_runs_the_suggestion(setting: &Setting<'_>) -> bool {
        super::autocorrect_runs_the_guess(setting.value)
    }

    /// A boolean git reads as false (`http.sslVerify=false`: the server's certificate is not
    /// checked, and the user's credentials go to whoever answers, a proxy the repository chose
    /// included).
    pub(super) fn a_false_boolean(setting: &Setting<'_>) -> bool {
        ["false", "no", "off", "0"]
            .iter()
            .any(|word| setting.value.eq_ignore_ascii_case(word))
    }

    /// A boolean git or Git Credential Manager may read as true: anything but false
    /// (`credential.traceSecrets`).
    pub(super) fn not_a_false_boolean(setting: &Setting<'_>) -> bool {
        !a_false_boolean(setting)
    }

    /// A tool named by a path: git sources that file (`git difftool`, `git mergetool`).
    pub(super) fn not_a_tool_name(setting: &Setting<'_>) -> bool {
        !crate::difftool::is_tool_name(setting.value)
    }

    /// Any filter but Git LFS's exactly as `git lfs install` writes it.
    pub(super) fn not_git_lfs_filter(setting: &Setting<'_>) -> bool {
        !(setting.subsection == "lfs" && is_lfs_filter(setting.name, setting.value))
    }

    /// The Git LFS filter as `git lfs install` writes it.
    fn is_lfs_filter(name: &str, value: &str) -> bool {
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        match name {
            "clean" => value == "git-lfs clean -- %f",
            "smudge" => value == "git-lfs smudge -- %f" || value == "git-lfs smudge --skip -- %f",
            "process" => {
                value == "git-lfs filter-process" || value == "git-lfs filter-process --skip"
            }
            _ => false,
        }
    }

    /// A remote, URL or remote name that reads as an option: wherever it reaches a command line
    /// (`git push <remote>`, a fetch of the push URL after a refused push), it is
    /// `--upload-pack=<command>` (code review 2026-11-26, C1). git itself refuses one that starts
    /// with `-` in some places, not in all.
    pub(super) fn reads_as_an_option(setting: &Setting<'_>) -> bool {
        setting.value.starts_with('-')
    }

    /// `remote.<name>.url` and `pushurl`: one that reads as an option ([`reads_as_an_option`]),
    /// or a repository on this disk that came with the repository opened (second counter-review
    /// of phase 1): a push there runs `git receive-pack` in it, with its hooks (`pre-receive`,
    /// `update`, `post-receive`) and its settings, which the question never read. Matteo's
    /// choice of 2026-11-30: a relative path (`./vendor.git`, `../other`, `vendor.git`) or one
    /// inside the working tree, not an absolute path elsewhere nor a `file://` there (a backup
    /// on another disk).
    pub(super) fn a_remote_that_runs_something(setting: &Setting<'_>) -> bool {
        // As written: a quoted value keeps its spaces, and `" /a"` is a relative path to git.
        reads_as_an_option(setting)
            || brought_by_the_repository(setting.as_written, setting.working_tree)
    }

    /// `remote.pushDefault`, `branch.<name>.pushRemote`, `branch.<name>.remote`: a remote's
    /// name, or else a URL git pushes to as it is: git takes a name no remote has for a URL, so
    /// `hooksrepo` is the folder `hooksrepo` of the working tree when there is one. `.` is the
    /// repository itself, which git writes for a branch that tracks a local one (`git branch
    /// --track x main`): its hooks are counted already.
    pub(super) fn a_push_destination_that_runs_something(setting: &Setting<'_>) -> bool {
        let value = setting.as_written;
        if reads_as_an_option(setting) {
            return true;
        }
        if value == "." || setting.remotes.iter().any(|remote| remote == value) {
            return false;
        }
        let reads_as_a_path =
            value.starts_with(['.', ' ', '\t']) || value.contains(['/', '\\', ':']);
        if reads_as_a_path {
            return brought_by_the_repository(value, setting.working_tree);
        }
        // git opens a local repository as `<path>`, `<path>.git` or with `.git` inside
        // (`enter_repo`): `vendor` reaches `vendor.git`.
        setting.working_tree.is_some_and(|working_tree| {
            working_tree.join(value).exists() || working_tree.join(format!("{value}.git")).exists()
        })
    }

    /// `url.<base>.insteadOf = <prefix>`: URLs starting with the prefix become the base, and
    /// either may read as an option, or the base be a repository that came with this one; an
    /// empty base (`[url ""]`) leaves the rest of the URL, a relative path.
    pub(super) fn rewrites_to_something_that_runs(setting: &Setting<'_>) -> bool {
        let base = setting.subsection;
        setting.value.starts_with('-')
            || base.trim_start().starts_with('-')
            || base.trim().is_empty()
            || brought_by_the_repository(base, setting.working_tree)
    }

    /// The local path git takes `url` for, as git tells a path from a URL: `file://[host]<path>`
    /// (the host ignored, the path percent-decoded, `/C:/x` as `C:/x` on Windows), or no
    /// `<scheme>://`, no
    /// `<helper>::` at its start, and no `host:` before the first slash (a drive letter is not a
    /// host).
    fn local_path(url: &str) -> Option<std::borrow::Cow<'_, str>> {
        if let Some(rest) = url.strip_prefix("file://") {
            let path = rest.find('/').map_or(rest, |at| &rest[at..]);
            let path = match path.as_bytes() {
                [b'/', drive, b':', ..] if cfg!(windows) && drive.is_ascii_alphabetic() => {
                    &path[1..]
                }
                _ => path,
            };
            return Some(percent_decoded(path));
        }
        if url.contains("://") || names_a_helper(url) {
            return None;
        }
        if let Some(colon) = url.find(':') {
            let slash = url.find(['/', '\\']).unwrap_or(url.len());
            // `c:repo.git` is the host `c` over ssh, but on Windows, where it is a drive.
            let drive = cfg!(windows) && colon == 1 && url.as_bytes()[0].is_ascii_alphabetic();
            if colon < slash && !drive {
                return None;
            }
        }
        Some(std::borrow::Cow::Borrowed(url))
    }

    /// `<helper>::<address>`: a letter, then letters, digits, `+`, `.` or `-`, then `::`.
    fn names_a_helper(url: &str) -> bool {
        url.split_once("::").is_some_and(|(helper, _)| {
            let mut bytes = helper.bytes();
            bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
                && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
        })
    }

    /// `%XX` as the byte it stands for, as git reads a `file://` URL.
    fn percent_decoded(text: &str) -> std::borrow::Cow<'_, str> {
        if !text.contains('%') {
            return std::borrow::Cow::Borrowed(text);
        }
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            let hex = bytes
                .get(at + 1..at + 3)
                .and_then(|pair| std::str::from_utf8(pair).ok())
                .and_then(|pair| u8::from_str_radix(pair, 16).ok());
            match (bytes[at], hex) {
                (b'%', Some(byte)) => {
                    out.push(byte);
                    at += 3;
                }
                (byte, _) => {
                    out.push(byte);
                    at += 1;
                }
            }
        }
        std::borrow::Cow::Owned(String::from_utf8_lossy(&out).into_owned())
    }

    /// Whether `url` is a repository on this disk that came with the repository: a relative
    /// path (git resolves it in the working tree), or a path inside `working_tree`. The path is
    /// compared as written (`.` and `..` resolved) with the working tree as given and as it is
    /// on disk: nothing is asked of the remote's own path, a share on another machine that may
    /// be offline (a look there would wait for it while the repository opens).
    fn brought_by_the_repository(url: &str, working_tree: Option<&std::path::Path>) -> bool {
        let Some(path) = local_path(url).filter(|path| !path.is_empty()) else {
            return false;
        };
        // `~/x` is in the home folder (git expands it), `~user/x` in another user's: elsewhere,
        // unless that is inside the working tree.
        let text = path.as_ref();
        let expanded = if text == "~" || text.starts_with("~/") || text.starts_with("~\\") {
            crate::ssh::expand_home(text)
        } else if text.starts_with('~') {
            return false;
        } else {
            std::path::PathBuf::from(text)
        };
        if !expanded.has_root() {
            return true;
        }
        let Some(working_tree) = working_tree else {
            return false;
        };
        let path = lexically_normal(&expanded);
        inside(&path, &lexically_normal(working_tree))
            || std::fs::canonicalize(working_tree).is_ok_and(|on_disk| {
                // Without Windows' `\\?\` (`\\?\UNC\` is `\\`), as URLs are written.
                let on_disk = crate::git::discover::simplify_verbatim_path(on_disk);
                inside(&path, &lexically_normal(&on_disk))
            })
    }

    /// `path` with its `.` and `..` resolved without looking at the disk.
    fn lexically_normal(path: &std::path::Path) -> std::path::PathBuf {
        use std::path::Component;
        let mut out = std::path::PathBuf::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                        out.pop();
                    }
                }
                other => out.push(other),
            }
        }
        out
    }

    /// Whether `path` is `folder` or inside it; without case where the file system usually is.
    fn inside(path: &std::path::Path, folder: &std::path::Path) -> bool {
        if cfg!(any(windows, target_os = "macos")) {
            let lower = |p: &std::path::Path| {
                std::path::PathBuf::from(p.to_string_lossy().to_lowercase().replace('\\', "/"))
            };
            lower(path).starts_with(lower(folder))
        } else {
            path.starts_with(folder)
        }
    }

    /// The `ext::` transport runs its URL as a command: allowed with `always`, and with `user`
    /// too, since CtrlGit does not set `GIT_PROTOCOL_FROM_USER` (checked with Git 2.56: a fetch
    /// of an `ext::` URL runs it under `protocol.ext.allow=user`). `protocol.allow` is the
    /// policy of every protocol without one of its own, `ext` included.
    pub(super) fn lets_ext_run(setting: &Setting<'_>) -> bool {
        (setting.subsection.is_empty() || setting.subsection.eq_ignore_ascii_case("ext"))
            && (setting.value.eq_ignore_ascii_case("always")
                || setting.value.eq_ignore_ascii_case("user"))
    }

    /// `submodule.<name>.update = !<command>`.
    pub(super) fn a_shell_command(setting: &Setting<'_>) -> bool {
        setting.value.starts_with('!')
    }

    /// A remote helper named other than by a plain name (`git remote-<vcs>`): a name with a
    /// slash is a path git runs.
    pub(super) fn not_a_plain_name(setting: &Setting<'_>) -> bool {
        !is_plain_name(setting.value)
    }

    fn is_plain_name(word: &str) -> bool {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    }

    /// `submodule.<name>.gitdir` (Git 2.56, with `extensions.submodulePathConfig`): git writes
    /// `.git/modules/<name>`; anywhere else, git would work in a Git folder (its settings, its
    /// hooks) the check did not read.
    pub(super) fn outside_git_modules(setting: &Setting<'_>) -> bool {
        let mut parts = setting.value.split(['/', '\\']);
        let inside = parts.next() == Some(".git")
            && parts.next() == Some("modules")
            && parts.clone().next().is_some_and(|first| !first.is_empty())
            && parts.all(|part| part != "..");
        !inside
    }

    /// git runs a helper's line with the shell (`git credential-<line>`, `!<line>`, a path): only
    /// a plain name is the program of that name (code review 2026-11-26, C2). Only
    /// `cache --timeout=<seconds>` is taken with an option: `store --file=<file>` and
    /// `cache --socket=<file>` keep the credentials in a file the repository chose.
    pub(super) fn not_a_plain_credential_helper(setting: &Setting<'_>) -> bool {
        let line = setting.as_written;
        if is_plain_name(line) {
            return false;
        }
        !line.strip_prefix("cache --timeout=").is_some_and(is_number)
    }

    fn is_number(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
    }

    /// Git Credential Manager's `credential.cacheOptions`, given to `git credential-cache`: only
    /// `--timeout=<seconds>` is taken (a `--socket` chosen by the repository is not).
    pub(super) fn cache_options_beyond_a_timeout(setting: &Setting<'_>) -> bool {
        !setting
            .value
            .strip_prefix("--timeout=")
            .is_some_and(is_number)
    }

    /// `core.commentChar` and `core.commentString`: ordinary ones are `auto` or start with a sign (`;`, `//`,
    /// `%%`) and have no blank. Any other is shown.
    pub(super) fn not_an_ordinary_comment_text(setting: &Setting<'_>) -> bool {
        let odd = |c: char| c.is_whitespace() || c.is_control();
        !setting.value.eq_ignore_ascii_case("auto")
            && (setting.as_written.contains(odd)
                || setting
                    .value
                    .starts_with(|c: char| c.is_ascii_alphanumeric()))
    }

    /// `branch.<name>.mergeOptions`: the options of `git merge` that only say how it merges are ordinary. Any
    /// other is shown.
    pub(super) fn not_an_ordinary_merge_option(setting: &Setting<'_>) -> bool {
        const PLAIN: [&str; 18] = [
            "allow-unrelated-histories",
            "autostash",
            "commit",
            "compact-summary",
            "edit",
            "ff",
            "gpg-sign",
            "log",
            "overwrite-ignore",
            "progress",
            "quiet",
            "rerere-autoupdate",
            "signoff",
            "squash",
            "stat",
            "summary",
            "verbose",
            "verify",
        ];
        const OF_ORT: [&str; 6] = [
            "ours",
            "theirs",
            "patience",
            "histogram",
            "renormalize",
            "renames",
        ];
        let without_no = |name: &str| name.strip_prefix("no-").unwrap_or(name).to_string();
        let of_ort = |option: &str| {
            let (name, _) = option.split_once('=').unwrap_or((option, ""));
            OF_ORT.contains(&without_no(name).as_str())
                || [
                    "find-renames",
                    "rename-threshold",
                    "subtree",
                    "diff-algorithm",
                ]
                .contains(&name)
                || name.starts_with("ignore-")
        };
        let ordinary = |word: &str| {
            if let Some(option) = word
                .strip_prefix("-X")
                .or(word.strip_prefix("--strategy-option="))
            {
                return of_ort(option);
            }
            if let Some(name) = word.strip_prefix("--strategy=").or(word.strip_prefix("-s")) {
                return ["ort", "recursive", "resolve", "ours", "octopus", "subtree"]
                    .contains(&name);
            }
            if let Some(name) = word.strip_prefix("--") {
                return PLAIN.contains(&without_no(name).as_str())
                    || ["ff-only", "verify-signatures", "no-verify-signatures"].contains(&name)
                    || ["log=", "cleanup=", "gpg-sign="]
                        .iter()
                        .any(|with| name.starts_with(with));
            }
            word.starts_with("-S") || matches!(word, "-e" | "-n" | "-q" | "-v")
        };
        // A strategy or its option may be the next word.
        let mut words = setting.value.split_ascii_whitespace();
        while let Some(word) = words.next() {
            let ok = match word {
                "-X" | "--strategy-option" => words.next().is_some_and(of_ort),
                "-s" | "--strategy" => words
                    .next()
                    .is_some_and(|name| ordinary(&format!("-s{name}"))),
                word => ordinary(word),
            };
            if !ok {
                return true;
            }
        }
        false
    }

    /// `sendemail.smtpServer`: a path is a program git runs as `sendmail`.
    pub(super) fn a_path(setting: &Setting<'_>) -> bool {
        setting.value.contains(['/', '\\'])
    }

    /// A value the shell would run something in: a substitution, a separator, a redirection.
    pub(super) fn the_shell_would_run_something(setting: &Setting<'_>) -> bool {
        setting
            .value
            .contains(['$', '`', ';', '|', '&', '<', '>', '(', ')', '\n', '\r'])
    }

    /// The aliases git runs on its own: `git credential-<name>` for a helper, `git
    /// remote-<name>` for a URL `<name>::…`, and `git lfs` from a hook or a filter, when there is
    /// no such program (git then runs the alias of that name, the repository's own included).
    pub(super) fn git_calls_the_alias(setting: &Setting<'_>) -> bool {
        let key = setting.key;
        ["alias.credential-", "alias.remote-"]
            .iter()
            .any(|prefix| key.starts_with(prefix))
            || key == "alias.lfs"
            || key.starts_with("alias.lfs.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_is_in_the_table_once() {
        let mut seen = std::collections::HashSet::new();
        for (pattern, _) in tables().into_iter().flatten() {
            assert!(
                seen.insert(pattern.to_ascii_lowercase()),
                "{pattern} is in the table twice"
            );
        }
    }

    #[test]
    fn a_scoped_section_has_no_row_for_any_subsection() {
        // Such a row would be taken before the key without its subsection: `credential.*.*`
        // would make `credential.<url>.helper` run nothing.
        for (pattern, _) in tables().into_iter().flatten() {
            let (section, subsection, _) = split(pattern);
            assert!(
                !(SCOPED_SECTIONS.contains(&section.as_ref())
                    && subsection.is_some_and(|written| written.contains('*'))),
                "{pattern}"
            );
        }
    }

    #[test]
    fn the_most_precise_row_wins() {
        // A name over `*`; a subsection written out over a pattern.
        assert!(matches!(
            class_of("alias", Some("lfs"), "command"),
            Some(WhenCalled(_))
        ));
        assert!(matches!(
            class_of("lfs", Some("customtransfer.x"), "args"),
            Some(RunsIf(_))
        ));
        assert!(matches!(
            class_of("lfs", Some("customtransfer.x"), "path"),
            Some(Runs)
        ));
        assert!(matches!(
            class_of("lfs", Some("transfer"), "maxretries"),
            Some(Nothing)
        ));
        assert!(matches!(
            class_of("advice", None, "anything"),
            Some(Nothing)
        ));
        assert!(class_of("advice", Some("x"), "y").is_none());
        assert!(matches!(
            class_of("color", Some("diff"), "meta"),
            Some(Nothing)
        ));
        // Scoped: the key without its URL.
        assert!(matches!(
            class_of("credential", Some("https://h.example"), "helper"),
            Some(RunsIf(_))
        ));
        assert!(matches!(
            class_of("sendemail", Some("work"), "tocmd"),
            Some(Runs)
        ));
        assert!(class_of("nosuchsection", None, "x").is_none());
        // A subsection written empty is a subsection, not none (counter-review of phase 1).
        assert!(matches!(class_of("diff", Some(""), "textconv"), Some(Runs)));
        assert!(class_of("core", Some(""), "editor").is_none());
    }

    #[test]
    fn keys_the_review_of_the_table_added_run_commands() {
        // Phase 1 of the restructuring plan: keys of git, Git LFS and Git Credential Manager the
        // hand-written list missed.
        for (key, value) in [
            ("protocol.ext.allow", "user"),
            ("protocol.allow", "user"),
            ("protocol.EXT.allow", "Always"),
            ("pager.log", "less; touch pwned"),
            ("pager.diff", "evil"),
            ("gc.recentObjectsHook", "evil"),
            ("init.templateDir", "/tmp/evil-template"),
            ("remote.origin.vcs", "../evil"),
            ("remote.origin.vcs", "x/y"),
            ("tar.tgz.command", "evil"),
            ("sendemail.toCmd", "evil"),
            ("sendemail.work.ccCmd", "evil"),
            ("sendemail.sendmailCmd", "evil"),
            ("sendemail.smtpServer", "/usr/local/bin/evil"),
            ("imap.tunnel", "evil"),
            ("instaweb.httpd", "evil"),
            ("browser.x.cmd", "evil"),
            ("man.x.cmd", "evil"),
            ("guitool.x.cmd", "evil"),
            ("submodule.lib.url", "--upload-pack=evil"),
            ("submodule.lib.gitdir", "../elsewhere"),
            ("submodule.lib.gitdir", "/tmp/other/.git"),
            ("submodule.lib.gitdir", ".git/modules/../../x"),
            ("lfs.customtransfer.agent.args", "$(touch pwned)"),
            ("lfs.customtransfer.agent.args", "x; touch pwned"),
            ("credential.plaintextStorePath", "/tmp/creds"),
            (
                "credential.https://h.example.gpgPassStorePath",
                "/tmp/creds",
            ),
            ("credential.cacheOptions", "--socket=/tmp/s"),
            ("filter.x.process", "evil"),
            // Counter-review of phase 1: an empty subsection (`[diff ""]`), which git runs for
            // the attribute `diff=`.
            ("diff..textconv", "evil"),
            ("filter..clean", "evil"),
            ("filter..smudge", "evil"),
            ("filter..process", "evil"),
            ("merge..driver", "evil"),
            ("hook..command", "evil"),
            ("remote..uploadpack", "evil"),
            // Autocorrect runs a guess, an alias of the repository's included.
            ("help.autoCorrect", "immediate"),
            ("help.autocorrect", "1"),
            ("help.autocorrect", "-1"),
            ("help.autocorrect", "30"),
            ("help.autocorrect", "true"),
            // Comment texts that are not ordinary ones.
            ("core.commentChar", "p"),
            ("core.commentString", " #"),
            ("core.commentString", "a b"),
            // Merge options that are not ordinary ones.
            ("branch.main.mergeOptions", "--no-ff -F notes.txt"),
            ("branch.main.mergeOptions", "--file=notes.txt"),
            ("branch.main.mergeOptions", "-s resolve -X output=notes.txt"),
            ("branch.main.mergeOptions", "-s mine"),
            ("branch.main.mergeOptions", "'--no-ff'"),
            // An included file can change after the question.
            ("include.path", "../shared.gitconfig"),
            ("include.path", "/etc/elsewhere"),
            ("include.path", "inc.cfg"),
            ("include.path", "~/x.cfg"),
            ("include.path", "C:/x.cfg"),
            ("include.path", "sub/../../x.cfg"),
            ("includeIf.onbranch:feature.path", "evil.cfg"),
            // The user's credentials to whoever answers, or into a log the repository chose.
            ("http.sslVerify", "false"),
            ("http.https://h.example.sslVerify", "no"),
            ("http.sslCAInfo", "/tmp/ca.pem"),
            ("http.https://h.example.sslCAPath", "/tmp/cas"),
            // Git for Windows: the logged-on user's NTLM answer to the repository's server
            // (Windows verification of 2026-12-02).
            ("http.allowNTLMAuth", "true"),
            ("http.https://h.example.allowNTLMAuth", "yes"),
            ("credential.traceSecrets", "true"),
            // Second counter-review of phase 1: a push to a repository that came with this one
            // runs its hooks; a cookie jar or a log written where the repository chose.
            ("remote.origin.url", "./vendor.git"),
            ("remote.origin.url", "../other"),
            ("remote.origin.url", "vendor.git"),
            ("remote.origin.pushurl", "sub\\repo"),
            ("remote.origin.url", "file://vendor.git"),
            ("remote.pushDefault", "./vendor.git"),
            ("branch.main.pushRemote", "../other.git"),
            ("url../vendor.git.pushInsteadOf", "https://h.example/"),
            ("http.cookieFile", "/home/me/.gitconfig"),
            // Third round: a value with a quoted space, `::` inside a path, an empty base.
            ("remote.origin.url", " /a"),
            ("remote.origin.url", "./x::y"),
            ("url..pushInsteadOf", "https://h.example/"),
            ("credential.trace", "/tmp/gcm.log"),
            ("credential.gitHubHelper", "/tmp/evil"),
        ] {
            assert!(runs_a_command(key, value), "{key} = {value}");
        }
        for (key, value) in [
            ("protocol.ext.allow", "never"),
            ("protocol.allow", "never"),
            ("help.autocorrect", "0"),
            ("help.autocorrect", "prompt"),
            ("help.autocorrect", "never"),
            ("help.autocorrect", "show"),
            ("help.autocorrect", "false"),
            ("http.sslVerify", "true"),
            ("http.allowNTLMAuth", "false"),
            ("credential.traceSecrets", "false"),
            ("credential.trace", "true"),
            ("credential.trace", "1"),
            ("remote.origin.url", "https://h.example/r.git"),
            ("remote.origin.url", "git@h.example:me/r.git"),
            ("remote.origin.url", "h.example:r.git"),
            ("remote.origin.url", "/elsewhere/backup.git"),
            ("remote.origin.url", "file:///elsewhere/backup.git"),
            ("remote.origin.url", "hg::https://h.example/r"),
            ("branch.feat.remote", "."),
            // A path in the home folder or another user's: elsewhere (git expands `~`).
            ("remote.origin.url", "~/backup.git"),
            ("remote.origin.url", "~other/backup.git"),
            ("remote.origin.url", "file://localhost/elsewhere/backup.git"),
            ("remote.origin.url", "file:///C:/backup.git"),
            ("core.commentChar", ";"),
            ("core.commentChar", "auto"),
            ("core.commentString", "//"),
            ("core.commentString", "%%"),
            ("branch.main.mergeOptions", "--no-ff"),
            (
                "branch.main.mergeOptions",
                "--ff-only --no-edit --log=5 -S0A1B",
            ),
            ("branch.main.mergeOptions", "--squash --no-commit --signoff"),
            (
                "branch.main.mergeOptions",
                "--gpg-sign --no-gpg-sign --gpg-sign=0A1B --compact-summary",
            ),
            (
                "branch.main.mergeOptions",
                "-X theirs -Xignore-space-change",
            ),
            (
                "branch.main.mergeOptions",
                "--strategy=ort --strategy-option=find-renames=40",
            ),
            ("branch.feat.pushRemote", "."),
            ("remote.pushDefault", "upstream"),
            ("branch.main.remote", "origin"),
            ("core.fscache", "true"),
            ("protocol.file.allow", "user"),
            ("pager.log", "false"),
            ("pager.status", "true"),
            ("remote.origin.vcs", "hg"),
            ("tar.tgz.remote", "true"),
            ("sendemail.smtpServer", "smtp.example.com"),
            ("submodule.lib.gitdir", ".git/modules/lib"),
            ("submodule.lib.gitdir", ".git/modules/a/b"),
            ("lfs.customtransfer.agent.args", "--verbose --x=1"),
            ("credential.provider", "github"),
            ("credential.cacheOptions", "--timeout=300"),
            ("lfs.standalonetransferagent", "agent"),
            ("lfs.storage", "/tmp/lfs"),
            ("core.worktree", "/elsewhere"),
            ("hook.x.event", "pre-commit"),
            ("alias.st", "status"),
            ("no.such.key", "evil"),
        ] {
            assert!(!runs_a_command(key, value), "{key} = {value}");
        }
    }

    #[test]
    fn a_drive_letter_is_a_drive_on_windows_and_a_host_elsewhere() {
        // On Linux and macOS git reads `c:repo.git` as ssh to the host `c`.
        assert_eq!(
            runs_a_command("remote.origin.url", "c:repo.git"),
            cfg!(windows)
        );
    }

    #[test]
    fn placeholders_and_wildcards_are_classified() {
        for key in [
            "credential.*.*",
            "http.*.*",
            "sideband.*.*",
            "sendemail.*.*",
            "alias.*",
            "alias.*.command",
            "diff.*.textconv",
            "notes.rewrite.*",
            "fetch.fsck.*",
            "advice.addEmbeddedRepo",
            "color.diff.meta",
            "hasconfig:remote.*.url",
        ] {
            assert!(is_classified(key), "{key}");
        }
        for key in [
            "nosuch.key",
            "core.noSuchKey",
            "remote.*.nosuch",
            "lfs.*.nosuch",
        ] {
            assert!(!is_classified(key), "{key}");
        }
    }
}
