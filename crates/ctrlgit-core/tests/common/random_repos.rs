//! Random repositories for the generated invariants (`tests/discard_invariants_generated.rs`,
//! phase 3 of `docs/reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`).
//!
//! A [`Case`] is a seed's choice of an action, of the bin's switch and of a list of
//! [`Element`]s; [`build`] makes the repository they describe in a folder of its own. Every
//! element owns the names that start with `e<id>` in one of [`FOLDERS`], so removing one (the
//! minimization of a failing case) leaves the others as they were; they meet in the folders they
//! share: an ignored folder, a folder with tracked files, a folder only of untracked ones.
//!
//! No dependency: [`Rng`] is SplitMix64. The same seed gives the same case on every platform;
//! only a link ([`Kind::Link`]) is built differently where links need a privilege (a file that
//! names its target, on Windows).
//!
//! Built only by the test that includes it (`#[path]`), not by every test of the crate.

use std::fs;
use std::path::{Path, PathBuf};

/// SplitMix64: small, fast, and the same numbers everywhere.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n` (`n` > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    /// True `percent` times in a hundred.
    pub fn chance(&mut self, percent: u64) -> bool {
        self.next_u64() % 100 < percent
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    /// One of `weighted`, each as likely as its weight.
    pub fn weighted<T: Copy>(&mut self, weighted: &[(u32, T)]) -> T {
        let total: u32 = weighted.iter().map(|(weight, _)| weight).sum();
        let mut at = self.below(total as usize) as u32;
        for (weight, item) in weighted {
            if at < *weight {
                return *item;
            }
            at -= weight;
        }
        unreachable!("the weights add up to the total")
    }
}

/// The seed of the `index`-th case of a run started from `seed`: case 0 is `seed` itself, so
/// `CTRLGIT_INVARIANT_SEED=<a case's seed> CTRLGIT_INVARIANT_CASES=1` runs that case alone. A
/// case's action is its seed's last decimal digit ([`Case::generate`]), and the seeds of a run
/// make it turn: any ten cases in a row run the ten actions, however few a platform runs.
pub fn case_seed(seed: u64, index: u64) -> u64 {
    if index == 0 {
        return seed;
    }
    let mut rng = Rng::new(seed ^ index.wrapping_mul(0xD1B5_4A32_D192_ED03));
    let mixed = rng.next_u64();
    // Wrapping: the same seeds, and no overflow for the last few numbers.
    (mixed - mixed % 10).wrapping_add((seed % 10 + index) % 10)
}

/// What the draw of a Hard Reset mixes with a case's seed ([`Case::generate`]): chosen so that
/// none of the seeds the plans and the roadmap name, nor the pinned ones, becomes a Hard Reset,
/// and that of the cases of the default seed the first ten keep the ten actions they had and the
/// eleventh is a Hard Reset (the eleven cases of the Windows run try every action).
pub const RESET_DRAW: u64 = 0x4A2D_0000_0000_2A0D;

/// The folders elements go in: the top, a tracked-or-not folder and one inside it, another, and
/// an ignored one (`.gitignore` has `logs/` and `*.log`).
pub const FOLDERS: [&str; 5] = ["", "a/", "a/b/", "c/", "logs/"];

/// What happens to a committed file before the action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Unchanged,
    Modified,
    Deleted,
    Staged,
    StagedThenModified,
    /// `git rm --cached`, the file still on disk with other content.
    StagedDeletionOnDisk,
    /// Marked *Assume Unchanged*, then changed.
    AssumeUnchanged,
    /// Marked *Skip Worktree*, then changed.
    SkipWorktree,
    /// A staged change, then marked *Assume Unchanged* and changed again.
    StagedThenAssumed,
    /// Replaced by a folder of the user's files.
    BecameFolder,
    /// Replaced by a folder holding a repository.
    BecameFolderWithRepository,
    /// Replaced by a repository at its very path (`rm f; git clone … f`: `git status` lists ` T
    /// f`, `git diff` `:100644 160000`). Never drawn by [`Element::change`]: half the files
    /// drawn [`Change::BecameFolderWithRepository`] become it, from numbers of their own
    /// ([`AT_THE_FILE_DRAW`]).
    BecameRepository,
    /// The same, then staged (`git add f`, git's "embedded git repository": `T  f`, a gitlink in
    /// the index where `HEAD` has a file). A third of the files drawn [`Change::BecameRepository`]
    /// become it, from the same numbers.
    BecameStagedRepository,
}

/// What [`Case::generate`] draws [`Change::BecameRepository`] from, apart from the rest (phase 6
/// of `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`, 07/12/2026), with the element's id: every
/// other part of a seed's case is what it was before, and `CTRLGIT_INVARIANT_AT_THE_FILE=off`
/// gives a seed printed before then the case it stood for. Chosen so that the seeds of the
/// classes fixed keep their cases (`the_seeds_of_the_classes_fixed_stay_fixed`).
pub const AT_THE_FILE_DRAW: u64 = 0xA7F1_1E00_0000_0E1F;

/// The state of a submodule (or of an embedded repository) before the action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inside {
    AtRecorded,
    /// Checked out at the commit before the one recorded (moved).
    OtherCommit,
    /// A tracked file changed inside.
    Work,
    /// An untracked file inside.
    Untracked,
    /// At the commit before, with an ignored file where the recorded commit has a file.
    IgnoredWhereRecordedHasFile,
    OtherCommitAndWork,
    /// Its `.git` broken: a submodule's names a folder that is not there, an embedded
    /// repository's lost its `HEAD` (git then looks at the folders above it).
    BrokenGit,
    /// A commit made inside on a detached `HEAD`, which no branch reaches: going back to the
    /// commit recorded would leave it to the reflog.
    LocalCommit,
}

/// How the action is given an element's paths (discards of files, *Put Back*, restore).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    No,
    /// Its rows of the list (`git status`).
    Rows,
    /// The folder it is in (its rows when at the top).
    Folder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A committed file (`e<id>.txt`); `history`: changed by the second commit; `on_target`:
    /// changed on the branch `target`.
    Tracked {
        change: Change,
        history: bool,
        on_target: bool,
    },
    Untracked,
    /// An ignored file (`e<id>.log`).
    Ignored,
    StagedNew {
        changed_after: bool,
    },
    /// An ignored file staged with `git add -f`.
    ForcedIgnored {
        changed_after: bool,
    },
    /// An untracked folder (`e<id>/`) with files deeper in it, maybe an ignored file and an
    /// empty folder.
    UntrackedFolder {
        with_ignored: bool,
        with_empty: bool,
    },
    /// A repository of its own in an untracked folder, maybe with unsaved work.
    Nested {
        work: bool,
    },
    /// A folder whose `.git` git cannot open.
    Broken {
        work: bool,
    },
    /// A bare repository (`e<id>.git/`), maybe with its `HEAD` lost.
    Bare {
        damaged: bool,
    },
    /// A linked worktree in an untracked folder.
    Worktree {
        work: bool,
    },
    /// A repository committed as a gitlink, with no `.gitmodules` entry.
    Embedded {
        inside: Inside,
    },
    /// A submodule; `hidden`: `ignore = all` in `.gitmodules`; `renamed`: `git mv` to
    /// `e<id>-moved`, staged.
    Submodule {
        inside: Inside,
        hidden: bool,
        renamed: bool,
    },
    /// A committed folder (`e<id>/`) replaced by a file of the same name.
    FolderBecameFile,
    /// What a checkout of `target` stopped half way left (`e<id>/a.txt`, `e<id>/b.txt`, the
    /// second maybe changed since), maybe with a broken repository in the same folder.
    HalfCheckout {
        b_changed: bool,
        with_repository: bool,
    },
    /// A stash applied by CtrlGit that git left in conflict (`e<id>.txt`, `e<id>-other.txt`).
    StashConflict,
    /// An untracked link to a folder outside the repository (a file naming it where links need
    /// a privilege).
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub id: usize,
    pub folder: &'static str,
    pub kind: Kind,
    pub pick: Pick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rev {
    Head,
    Previous,
    Target,
}

impl Rev {
    pub fn name(self) -> &'static str {
        match self {
            Rev::Head => "HEAD",
            Rev::Previous => "HEAD~1",
            Rev::Target => "target",
        }
    }
}

/// Every action with a preview (`ops::WorkingTreeAction`), with what the seed chose for it; the
/// paths are read from the repository once it is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionSpec {
    DiscardFiles,
    DiscardUnstagedFiles,
    DiscardUnstagedChanges,
    DiscardAll,
    PutBack,
    UndoStashApply,
    Restore {
        rev: Rev,
        remove_if_absent: bool,
    },
    CheckoutWithAutostash,
    DiscardSubmodule {
        remove_untracked: bool,
    },
    Deinit {
        force: bool,
    },
    /// `ops::hard_reset_asked` to `rev` (phase 2a of the restructuring's residues).
    HardReset {
        rev: Rev,
    },
}

impl ActionSpec {
    /// Its name, the same for every choice of its arguments.
    pub fn name(self) -> &'static str {
        match self {
            ActionSpec::DiscardFiles => "DiscardFiles",
            ActionSpec::DiscardUnstagedFiles => "DiscardUnstagedFiles",
            ActionSpec::DiscardUnstagedChanges => "DiscardUnstagedChanges",
            ActionSpec::DiscardAll => "DiscardAll",
            ActionSpec::PutBack => "PutBack",
            ActionSpec::UndoStashApply => "UndoStashApply",
            ActionSpec::Restore { .. } => "Restore",
            ActionSpec::CheckoutWithAutostash => "CheckoutWithAutostash",
            ActionSpec::DiscardSubmodule { .. } => "DiscardSubmodule",
            ActionSpec::Deinit { .. } => "Deinit",
            ActionSpec::HardReset { .. } => "HardReset",
        }
    }

    pub const NAMES: [&'static str; 11] = [
        "DiscardFiles",
        "DiscardUnstagedFiles",
        "DiscardUnstagedChanges",
        "DiscardAll",
        "PutBack",
        "UndoStashApply",
        "Restore",
        "CheckoutWithAutostash",
        "DiscardSubmodule",
        "Deinit",
        "HardReset",
    ];
}

#[derive(Clone, PartialEq, Eq)]
pub struct Case {
    pub seed: u64,
    pub bin: bool,
    pub action: ActionSpec,
    /// Whether the discards of files are also given the rows no element owns (`.gitmodules`).
    pub rest: bool,
    pub elements: Vec<Element>,
    /// A sparse checkout around the elements, or none.
    pub sparse: Option<Sparse>,
    /// Ignore rules not committed, and what they ignore, or none.
    pub rules: Option<Rules>,
}

/// A sparse checkout whose patterns take in every element (code review 2026-12-01b, A2: the
/// shape the generator did not build). git (2.36 and later) clears the Skip Worktree bit of a
/// file it finds on disk as it reads the index, and lists that file as any other: each file
/// marked Skip Worktree ([`Change::SkipWorktree`]) is then a changed file whose bit only the
/// index file keeps, as CtrlGit reads without writing the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sparse {
    /// Cone mode (the top folders of `main` and `target`), or the patterns `/*`.
    pub cone: bool,
    /// A sparse index (cone mode only).
    pub index: bool,
    /// A committed file the patterns leave out ([`SPARSE_OUTSIDE`]), written by the user.
    pub outside: bool,
}

/// Ignore rules the user has not committed, which a discard takes back or deletes with the rest:
/// the files they ignore must stay (the search for lost work of 24/12/2026, DISCARD-1). No element
/// owns them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rules {
    /// A line added to the committed `.gitignore`, not staged.
    Changed,
    /// The same, staged.
    Staged,
    /// A new folder ([`RULES_FOLDER`]) with a `.gitignore` of its own.
    NewFolder,
}

/// What [`Rules::Changed`] and [`Rules::Staged`] ignore, at the top.
pub const RULES_FILE: &str = "zz-local.secret";
/// The new folder of [`Rules::NewFolder`].
pub const RULES_FOLDER: &str = "zz-tool/";

/// The committed file a sparse checkout leaves out, which the user writes ([`Sparse::outside`]):
/// no element owns it.
pub const SPARSE_OUTSIDE: &str = "sparse-out/far.txt";

/// As derived, with `sparse` only when there is one: a seed without a sparse checkout prints the
/// case it printed before the field was added (the plan's seeds, `PINNED`).
impl std::fmt::Debug for Case {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut case = f.debug_struct("Case");
        case.field("seed", &self.seed)
            .field("bin", &self.bin)
            .field("action", &self.action)
            .field("rest", &self.rest)
            .field("elements", &self.elements);
        if let Some(sparse) = &self.sparse {
            case.field("sparse", sparse);
        }
        if let Some(rules) = &self.rules {
            case.field("rules", rules);
        }
        case.finish()
    }
}

impl Case {
    /// The case of `seed`: the action its last decimal digit says ([`case_seed`] turns it), the
    /// bin and the action's arguments, then one to eight elements, and the element the action
    /// needs to do anything when none was drawn (a submodule for *Deinitialize*…).
    pub fn generate(seed: u64) -> Case {
        let mut rng = Rng::new(seed);
        let bin = rng.chance(50);
        let action = match seed % 10 {
            0 => ActionSpec::DiscardFiles,
            1 => ActionSpec::DiscardUnstagedFiles,
            2 => ActionSpec::DiscardUnstagedChanges,
            3 => ActionSpec::DiscardAll,
            4 => ActionSpec::PutBack,
            5 => ActionSpec::UndoStashApply,
            6 => ActionSpec::Restore {
                rev: rng.pick(&[Rev::Head, Rev::Previous, Rev::Target]),
                remove_if_absent: rng.chance(50),
            },
            7 => ActionSpec::CheckoutWithAutostash,
            8 => ActionSpec::DiscardSubmodule {
                remove_untracked: rng.chance(50),
            },
            _ => ActionSpec::Deinit {
                force: rng.chance(70),
            },
        };
        // A Hard Reset in one case in ten, drawn from numbers of its own (as the sparse checkout
        // below): the elements of a seed's case are what they were before it came (2026-12-05),
        // and `CTRLGIT_INVARIANT_RESET=off` gives a seed printed before then the action it
        // stood for. A seed of the plan and the roadmap keeps its action ([`RESET_DRAW`]).
        let mut draw = Rng::new(seed ^ RESET_DRAW);
        let reset_on = std::env::var("CTRLGIT_INVARIANT_RESET").map_or(true, |v| v != "off");
        let action = if draw.chance(10) && reset_on {
            ActionSpec::HardReset {
                rev: draw.pick(&[Rev::Head, Rev::Previous, Rev::Target]),
            }
        } else {
            action
        };
        let rest = rng.chance(30);
        let count = 1 + rng.below(8);
        let mut elements: Vec<Element> = (0..count)
            .map(|id| Element::generate(&mut rng, id))
            .collect();
        // At most one stash in conflict: only the last one made can be applied.
        let mut stash = false;
        elements.retain(|element| {
            let keep = !(stash && element.kind == Kind::StashConflict);
            stash |= element.kind == Kind::StashConflict;
            keep
        });
        let needed = match action {
            ActionSpec::PutBack => (!elements
                .iter()
                .any(|e| matches!(e.kind, Kind::HalfCheckout { .. })))
            .then(|| Kind::HalfCheckout {
                b_changed: rng.chance(40),
                with_repository: rng.chance(40),
            }),
            ActionSpec::UndoStashApply => (!stash).then_some(Kind::StashConflict),
            ActionSpec::DiscardSubmodule { .. } | ActionSpec::Deinit { .. } => (!elements
                .iter()
                .any(|e| matches!(e.kind, Kind::Submodule { .. })))
            .then(|| Kind::Submodule {
                inside: Element::inside(&mut rng),
                hidden: rng.chance(30),
                renamed: rng.chance(20),
            }),
            ActionSpec::CheckoutWithAutostash => (!elements.iter().any(|e| {
                matches!(
                    e.kind,
                    Kind::Tracked {
                        on_target: true,
                        change: Change::Modified | Change::StagedThenModified,
                        ..
                    }
                )
            }))
            .then_some(Kind::Tracked {
                change: Change::Modified,
                history: false,
                on_target: true,
            }),
            ActionSpec::Restore { .. } => (!elements
                .iter()
                .any(|e| matches!(e.kind, Kind::Tracked { .. }) && e.pick != Pick::No))
            .then(|| Kind::Tracked {
                change: Element::change(&mut rng),
                history: rng.chance(50),
                on_target: rng.chance(30),
            }),
            _ => None,
        };
        if let Some(kind) = needed {
            let id = elements.iter().map(|e| e.id + 1).max().unwrap_or(0);
            elements.push(Element {
                id,
                folder: rng.pick(&FOLDERS),
                kind,
                pick: Pick::Rows,
            });
        }
        // A repository at the very path of the file it replaced, for half the files a folder
        // with a repository replaced: from numbers of their own ([`AT_THE_FILE_DRAW`]).
        let at_the_file_on =
            std::env::var("CTRLGIT_INVARIANT_AT_THE_FILE").map_or(true, |v| v != "off");
        for element in &mut elements {
            let id = (element.id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            if let Kind::Tracked { change, .. } = &mut element.kind
                && *change == Change::BecameFolderWithRepository
                && at_the_file_on
            {
                let mut draw = Rng::new(seed ^ AT_THE_FILE_DRAW ^ id);
                if draw.chance(50) {
                    *change = if draw.chance(33) {
                        Change::BecameStagedRepository
                    } else {
                        Change::BecameRepository
                    };
                }
            }
        }
        // From numbers of its own: the rest of a seed's case is what it was before the sparse
        // checkout came (2026-12-01), and `CTRLGIT_INVARIANT_SPARSE=off` gives a seed printed
        // before then the case it stood for.
        let mut form = Rng::new(seed ^ 0x5BA2_5E00_0000_0A2A);
        let sparse_on = std::env::var("CTRLGIT_INVARIANT_SPARSE").map_or(true, |v| v != "off");
        let sparse = (form.chance(25) && sparse_on).then(|| {
            let cone = form.chance(70);
            Sparse {
                cone,
                index: cone && form.chance(50),
                outside: form.chance(50),
            }
        });
        // From numbers of its own too: `CTRLGIT_INVARIANT_RULES=off` gives a seed printed before
        // 24/12/2026 the case it stood for.
        let mut drawn = Rng::new(seed ^ 0x1640_0E00_0000_0D15);
        let rules_on = std::env::var("CTRLGIT_INVARIANT_RULES").map_or(true, |v| v != "off");
        let rules = (drawn.chance(30) && rules_on)
            .then(|| drawn.pick(&[Rules::Changed, Rules::Staged, Rules::NewFolder]));
        Case {
            seed,
            bin,
            action,
            rest,
            elements,
            sparse,
            rules,
        }
    }
}

impl Element {
    fn change(rng: &mut Rng) -> Change {
        rng.pick(&[
            Change::Unchanged,
            Change::Modified,
            Change::Modified,
            Change::Deleted,
            Change::Staged,
            Change::StagedThenModified,
            Change::StagedDeletionOnDisk,
            Change::AssumeUnchanged,
            Change::SkipWorktree,
            Change::StagedThenAssumed,
            Change::BecameFolder,
            Change::BecameFolderWithRepository,
        ])
    }

    fn inside(rng: &mut Rng) -> Inside {
        rng.pick(&[
            Inside::AtRecorded,
            Inside::OtherCommit,
            Inside::Work,
            Inside::Untracked,
            Inside::IgnoredWhereRecordedHasFile,
            Inside::OtherCommitAndWork,
            Inside::BrokenGit,
            Inside::LocalCommit,
        ])
    }

    fn generate(rng: &mut Rng, id: usize) -> Element {
        #[derive(Clone, Copy)]
        enum K {
            Tracked,
            Untracked,
            Ignored,
            StagedNew,
            ForcedIgnored,
            UntrackedFolder,
            Nested,
            Broken,
            Bare,
            Worktree,
            Embedded,
            Submodule,
            FolderBecameFile,
            HalfCheckout,
            StashConflict,
            Link,
        }
        let kind = match rng.weighted(&[
            (28, K::Tracked),
            (7, K::Untracked),
            (5, K::Ignored),
            (5, K::StagedNew),
            (4, K::ForcedIgnored),
            (7, K::UntrackedFolder),
            (6, K::Nested),
            (6, K::Broken),
            (5, K::Bare),
            (4, K::Worktree),
            (4, K::Embedded),
            (7, K::Submodule),
            (4, K::FolderBecameFile),
            (3, K::HalfCheckout),
            (2, K::StashConflict),
            (3, K::Link),
        ]) {
            K::Tracked => Kind::Tracked {
                change: Self::change(rng),
                history: rng.chance(40),
                on_target: rng.chance(30),
            },
            K::Untracked => Kind::Untracked,
            K::Ignored => Kind::Ignored,
            K::StagedNew => Kind::StagedNew {
                changed_after: rng.chance(40),
            },
            K::ForcedIgnored => Kind::ForcedIgnored {
                changed_after: rng.chance(40),
            },
            K::UntrackedFolder => Kind::UntrackedFolder {
                with_ignored: rng.chance(40),
                with_empty: rng.chance(30),
            },
            K::Nested => Kind::Nested {
                work: rng.chance(60),
            },
            K::Broken => Kind::Broken {
                work: rng.chance(60),
            },
            K::Bare => Kind::Bare {
                damaged: rng.chance(30),
            },
            K::Worktree => Kind::Worktree {
                work: rng.chance(60),
            },
            K::Embedded => Kind::Embedded {
                inside: Self::inside(rng),
            },
            K::Submodule => Kind::Submodule {
                inside: Self::inside(rng),
                hidden: rng.chance(30),
                renamed: rng.chance(20),
            },
            K::FolderBecameFile => Kind::FolderBecameFile,
            K::HalfCheckout => Kind::HalfCheckout {
                b_changed: rng.chance(40),
                with_repository: rng.chance(40),
            },
            K::StashConflict => Kind::StashConflict,
            K::Link => Kind::Link,
        };
        let folder = rng.pick(&FOLDERS);
        let pick = rng.weighted(&[(3, Pick::No), (5, Pick::Rows), (2, Pick::Folder)]);
        Element {
            id,
            folder,
            kind,
            pick,
        }
    }

    /// `e<id>` in its folder.
    pub fn stem(&self) -> String {
        format!("{}e{}", self.folder, self.id)
    }

    /// The path of its main file or folder, from the top, where it is when the action runs.
    pub fn path(&self) -> String {
        let stem = self.stem();
        match self.kind {
            Kind::Tracked { .. }
            | Kind::Untracked
            | Kind::StagedNew { .. }
            | Kind::StashConflict => format!("{stem}.txt"),
            Kind::Ignored | Kind::ForcedIgnored { .. } => format!("{stem}.log"),
            Kind::Bare { .. } => format!("{stem}.git"),
            Kind::Submodule { renamed: true, .. } => format!("{stem}-moved"),
            Kind::Link => format!("{stem}-link"),
            _ => stem,
        }
    }

    /// The paths it owns: a row of the list is the element's when it is one of them, under one,
    /// or a folder above one.
    pub fn owned(&self) -> Vec<String> {
        let mut owned = vec![self.path()];
        match self.kind {
            Kind::Submodule { renamed: true, .. } => owned.push(self.stem()),
            Kind::StashConflict => owned.push(format!("{}-other.txt", self.stem())),
            _ => {}
        }
        owned
    }

    pub fn owns(&self, row: &str) -> bool {
        let row = row.trim_end_matches('/');
        self.owned().iter().any(|owned| {
            row == owned
                || row.starts_with(&format!("{owned}/"))
                || owned.starts_with(&format!("{row}/"))
        })
    }
}

/// What the tests need to know of a repository [`build`] made.
#[derive(Debug, Default)]
pub struct Built {
    pub root: PathBuf,
    /// The repositories in it whose every file must stay as it is, from the top, ending in `/`:
    /// nested, broken, bare, worktrees, the `.git` of an embedded repository, one in a folder
    /// that took a committed file's place.
    pub repositories: Vec<String>,
    /// The paths of the submodules and embedded repositories, where they are now.
    pub gitlinks: Vec<String>,
    /// The first submodule, for *Discard Submodule Changes* and `deinit`.
    pub submodule: Option<String>,
    /// What a stopped checkout of `target` left, as *Put Back* is given it.
    pub half_done: Vec<String>,
    /// The committed files an element picked, for the restore.
    pub restore_paths: Vec<String>,
    /// Files outside the repository a link points at, with their content.
    pub outside: Vec<(PathBuf, Vec<u8>)>,
}

/// `git` in `dir`, isolated from the machine's configuration; panics with its error.
pub fn git(dir: &Path, args: &[&str]) -> String {
    // No automatic maintenance after a fixture's commit: `git maintenance run --auto --detach`
    // outlives the commit, and its `.git/objects/maintenance.lock` in a nested repository came
    // after a test's first look at the files and failed the comparison (macOS runners, phase 1d
    // of the 0.34 plan); the trace of every git process showed only the fixture's commit and
    // its maintenance in the nested repository, never a command of CtrlGit.
    let output = super::common::git()
        .args(["-c", "maintenance.auto=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("a parent")).expect("create folders");
    fs::write(file, content).expect("write a file");
}

pub fn init(repo: &Path) {
    fs::create_dir_all(repo).expect("create the repository");
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
}

fn commit_everything(repo: &Path, message: &str) {
    git(repo, &["add", "-A", "-f"]);
    git(repo, &["commit", "-q", "--allow-empty", "-m", message]);
}

/// A repository with one commit holding `file`.
fn repository_with(repo: &Path, file: &str, content: &str) {
    init(repo);
    write(repo, file, content);
    commit_everything(repo, file);
}

/// A folder whose `.git` git cannot open: objects and refs, no `HEAD`.
fn broken_repository(folder: &Path) {
    let git_dir = folder.join(".git");
    fs::create_dir_all(git_dir.join("objects/aa")).expect("objects");
    fs::create_dir_all(git_dir.join("refs/heads")).expect("refs");
    fs::write(git_dir.join("objects/aa/object"), "an object").expect("an object");
}

/// Builds `case` in `area` (a new folder of its own): the repository is `area/repo`, the
/// sources of its submodules and what its links point at are beside it.
pub fn build(case: &Case, area: &Path) -> Built {
    let root = area.join("repo");
    init(&root);
    write(&root, ".gitignore", "*.log\nlogs/\n");
    let mut built = Built {
        root: root.clone(),
        ..Built::default()
    };
    let elements = &case.elements;

    // The first commit: every element's committed files.
    if case.sparse.is_some_and(|sparse| sparse.outside) {
        write(&root, SPARSE_OUTSIDE, "committed, left out\n");
    }
    for element in elements {
        let stem = element.stem();
        let id = element.id;
        match element.kind {
            Kind::Tracked { .. } => write(&root, &element.path(), &format!("e{id} committed\n")),
            Kind::FolderBecameFile => {
                write(&root, &format!("{stem}/x.txt"), &format!("e{id} x\n"));
                write(&root, &format!("{stem}/y.txt"), &format!("e{id} y\n"));
            }
            Kind::StashConflict => {
                write(&root, &format!("{stem}.txt"), &format!("e{id} base\n"));
                write(
                    &root,
                    &format!("{stem}-other.txt"),
                    &format!("e{id} other\n"),
                );
            }
            _ => {}
        }
    }
    commit_everything(&root, "base");

    // The second commit, and the stash it will conflict with, set aside before it.
    for element in elements {
        let stem = element.stem();
        match element.kind {
            Kind::Tracked { history: true, .. } => {
                write(&root, &element.path(), &format!("e{} second\n", element.id))
            }
            Kind::StashConflict => {
                write(
                    &root,
                    &format!("{stem}.txt"),
                    &format!("e{} stashed\n", element.id),
                );
                write(
                    &root,
                    &format!("{stem}-other.txt"),
                    &format!("e{} stashed other\n", element.id),
                );
                git(
                    &root,
                    &[
                        "stash",
                        "push",
                        "-q",
                        "-m",
                        "wip",
                        "--",
                        &format!("{stem}.txt"),
                        &format!("{stem}-other.txt"),
                    ],
                );
                write(
                    &root,
                    &format!("{stem}.txt"),
                    &format!("e{} committed meanwhile\n", element.id),
                );
            }
            _ => {}
        }
    }
    commit_everything(&root, "second");

    // The branch `target`: what an autostash checkout and a stopped checkout go to.
    git(&root, &["checkout", "-q", "-b", "target"]);
    for element in elements {
        let stem = element.stem();
        match element.kind {
            Kind::Tracked {
                on_target: true, ..
            } => write(
                &root,
                &element.path(),
                &format!("e{} on target\n", element.id),
            ),
            Kind::HalfCheckout { .. } => {
                write(
                    &root,
                    &format!("{stem}/a.txt"),
                    &format!("e{} a\n", element.id),
                );
                write(
                    &root,
                    &format!("{stem}/b.txt"),
                    &format!("e{} b\n", element.id),
                );
            }
            _ => {}
        }
    }
    commit_everything(&root, "target");
    git(&root, &["checkout", "-q", "main"]);

    // Submodules and embedded repositories, committed.
    let mut gitlinks = false;
    for element in elements {
        let stem = element.stem();
        match element.kind {
            Kind::Embedded { .. } => {
                let repo = root.join(&stem);
                repository_with(&repo, "e.txt", &format!("e{} one\n", element.id));
                write(&repo, "e.txt", &format!("e{} two\n", element.id));
                commit_everything(&repo, "two");
                git(
                    &root,
                    &[
                        "-c",
                        "advice.addEmbeddedRepo=false",
                        "add",
                        "-f",
                        "--",
                        &stem,
                    ],
                );
                gitlinks = true;
            }
            Kind::Submodule { hidden, .. } => {
                let source = area.join(format!("source-e{}", element.id));
                repository_with(&source, ".gitignore", "cfg\n");
                write(&source, "lib.txt", &format!("e{} one\n", element.id));
                commit_everything(&source, "one");
                write(&source, "lib.txt", &format!("e{} two\n", element.id));
                write(
                    &source,
                    "cfg",
                    &format!("e{} committed settings\n", element.id),
                );
                commit_everything(&source, "two");
                git(
                    &root,
                    &[
                        "-c",
                        "protocol.file.allow=always",
                        "submodule",
                        "add",
                        "-q",
                        "-f",
                        source.to_str().expect("a UTF-8 path"),
                        &stem,
                    ],
                );
                // Git for Windows' own configuration turns `core.autocrlf` on: the submodule's
                // checkouts by CtrlGit must write what its commits hold.
                git(&root.join(&stem), &["config", "core.autocrlf", "false"]);
                if hidden {
                    git(
                        &root,
                        &[
                            "config",
                            "-f",
                            ".gitmodules",
                            &format!("submodule.{stem}.ignore"),
                            "all",
                        ],
                    );
                    git(&root, &["add", ".gitmodules"]);
                }
                gitlinks = true;
            }
            _ => {}
        }
    }
    if gitlinks {
        git(&root, &["commit", "-qm", "gitlinks"]);
    }

    // The sparse checkout: before the working tree, which it would leave alone anyway.
    if let Some(sparse) = case.sparse {
        git(&root, &["config", "advice.sparseIndexExpanded", "false"]);
        let left_out = SPARSE_OUTSIDE.split('/').next().expect("a folder");
        if sparse.cone {
            // The elements' folders, committed or not yet (a file staged later goes there), and
            // every folder `main` and `target` have.
            let mut folders: std::collections::BTreeSet<String> = FOLDERS
                .iter()
                .filter_map(|folder| folder.split('/').next())
                .filter(|folder| !folder.is_empty())
                .map(str::to_string)
                .collect();
            for branch in ["main", "target"] {
                // Trees only: a gitlink at the top is no folder to git's cone.
                for line in git(&root, &["ls-tree", branch]).lines() {
                    if let Some((meta, folder)) = line.split_once('\t')
                        && meta.split(' ').nth(1) == Some("tree")
                        && folder != left_out
                    {
                        folders.insert(folder.to_string());
                    }
                }
            }
            let mut args = vec!["sparse-checkout", "set", "--cone"];
            args.push(if sparse.index {
                "--sparse-index"
            } else {
                "--no-sparse-index"
            });
            args.extend(folders.iter().map(String::as_str));
            git(&root, &args);
        } else {
            let exclude = format!("!/{left_out}/");
            git(
                &root,
                &[
                    "sparse-checkout",
                    "set",
                    "--no-cone",
                    "/*",
                    exclude.as_str(),
                ],
            );
        }
    }

    // The working tree.
    for element in elements {
        let stem = element.stem();
        let path = element.path();
        let id = element.id;
        match element.kind {
            Kind::Tracked { change, .. } => match change {
                Change::Unchanged => {}
                Change::Modified => write(&root, &path, &format!("e{id} mine\n")),
                Change::Deleted => fs::remove_file(root.join(&path)).expect("delete"),
                Change::Staged => {
                    write(&root, &path, &format!("e{id} staged\n"));
                    git(&root, &["add", "-f", "--", &path]);
                }
                Change::StagedThenModified => {
                    write(&root, &path, &format!("e{id} staged\n"));
                    git(&root, &["add", "-f", "--", &path]);
                    write(&root, &path, &format!("e{id} mine\n"));
                }
                Change::StagedDeletionOnDisk => {
                    git(&root, &["rm", "-q", "--cached", "--", &path]);
                    write(&root, &path, &format!("e{id} kept on disk\n"));
                }
                Change::AssumeUnchanged | Change::SkipWorktree => {
                    let flag = if change == Change::AssumeUnchanged {
                        "--assume-unchanged"
                    } else {
                        "--skip-worktree"
                    };
                    git(&root, &["update-index", flag, "--", &path]);
                    write(&root, &path, &format!("e{id} local\n"));
                }
                Change::StagedThenAssumed => {
                    write(&root, &path, &format!("e{id} staged\n"));
                    git(&root, &["add", "-f", "--", &path]);
                    git(&root, &["update-index", "--assume-unchanged", "--", &path]);
                    write(&root, &path, &format!("e{id} local\n"));
                }
                Change::BecameFolder => {
                    fs::remove_file(root.join(&path)).expect("delete");
                    write(
                        &root,
                        &format!("{path}/notes.txt"),
                        &format!("e{id} notes\n"),
                    );
                }
                Change::BecameFolderWithRepository => {
                    fs::remove_file(root.join(&path)).expect("delete");
                    write(
                        &root,
                        &format!("{path}/notes.txt"),
                        &format!("e{id} notes\n"),
                    );
                    repository_with(
                        &root.join(&path).join("repo"),
                        "h.txt",
                        &format!("e{id} history\n"),
                    );
                    built.repositories.push(format!("{path}/repo/"));
                }
                Change::BecameRepository | Change::BecameStagedRepository => {
                    fs::remove_file(root.join(&path)).expect("delete");
                    repository_with(&root.join(&path), "h.txt", &format!("e{id} history\n"));
                    if change == Change::BecameStagedRepository {
                        // `--sparse`: the file may be one git took for outside the cone.
                        git(&root, &["add", "-f", "--sparse", "--", &path]);
                    }
                    built.repositories.push(format!("{path}/"));
                }
            },
            Kind::Untracked => write(&root, &path, &format!("e{id} untracked\n")),
            Kind::Ignored => write(&root, &path, &format!("e{id} ignored\n")),
            Kind::StagedNew { changed_after } => {
                write(&root, &path, &format!("e{id} new\n"));
                git(&root, &["add", "-f", "--", &path]);
                if changed_after {
                    write(&root, &path, &format!("e{id} new, changed\n"));
                }
            }
            Kind::ForcedIgnored { changed_after } => {
                write(&root, &path, &format!("e{id} ignored, staged\n"));
                git(&root, &["add", "-f", "--", &path]);
                if changed_after {
                    write(&root, &path, &format!("e{id} ignored, changed\n"));
                }
            }
            Kind::UntrackedFolder {
                with_ignored,
                with_empty,
            } => {
                write(&root, &format!("{stem}/one.txt"), &format!("e{id} one\n"));
                write(
                    &root,
                    &format!("{stem}/deep/two.txt"),
                    &format!("e{id} two\n"),
                );
                if with_ignored {
                    write(
                        &root,
                        &format!("{stem}/deep/x.log"),
                        &format!("e{id} ignored\n"),
                    );
                }
                if with_empty {
                    fs::create_dir_all(root.join(&stem).join("empty/inside")).expect("folders");
                }
            }
            Kind::Nested { work } => {
                repository_with(&root.join(&stem), "n.txt", &format!("e{id} n\n"));
                if work {
                    write(
                        &root,
                        &format!("{stem}/unsaved.txt"),
                        &format!("e{id} unsaved\n"),
                    );
                }
                built.repositories.push(format!("{stem}/"));
            }
            Kind::Broken { work } => {
                broken_repository(&root.join(&stem));
                if work {
                    write(&root, &format!("{stem}/work.txt"), &format!("e{id} work\n"));
                }
                built.repositories.push(format!("{stem}/"));
            }
            Kind::Bare { damaged } => {
                let bare = root.join(&path);
                fs::create_dir_all(&bare).expect("a folder");
                git(&bare, &["init", "-q", "--bare"]);
                if damaged {
                    fs::remove_file(bare.join("HEAD")).expect("lose HEAD");
                }
                built.repositories.push(format!("{path}/"));
            }
            Kind::Worktree { work } => {
                git(
                    &root,
                    &[
                        "worktree",
                        "add",
                        "-q",
                        "-b",
                        &format!("w{id}"),
                        &stem,
                        "main",
                    ],
                );
                if work {
                    write(
                        &root,
                        &format!("{stem}/unsaved.txt"),
                        &format!("e{id} unsaved\n"),
                    );
                }
                built.repositories.push(format!("{stem}/"));
            }
            Kind::Embedded { inside } => {
                put_inside(&root.join(&stem), inside, "e.txt", id);
                built.repositories.push(format!("{stem}/.git/"));
                built.gitlinks.push(stem);
            }
            Kind::Submodule {
                inside, renamed, ..
            } => {
                if renamed {
                    git(&root, &["mv", "--", &stem, &path]);
                }
                put_inside(&root.join(&path), inside, "lib.txt", id);
                built.gitlinks.push(path.clone());
                if built.submodule.is_none() {
                    built.submodule = Some(path.clone());
                }
            }
            Kind::FolderBecameFile => {
                fs::remove_dir_all(root.join(&stem)).expect("delete the folder");
                write(
                    &root,
                    &stem,
                    &format!("e{id} a file where the folder was\n"),
                );
            }
            Kind::HalfCheckout {
                with_repository, ..
            } => {
                if with_repository {
                    broken_repository(&root.join(&stem).join("copy"));
                    built.repositories.push(format!("{stem}/copy/"));
                }
            }
            Kind::StashConflict => {}
            Kind::Link => {
                let outside = case_outside(area, id);
                write(&outside, "kept.txt", "outside the repository\n");
                built.outside.push((
                    outside.join("kept.txt"),
                    b"outside the repository\n".to_vec(),
                ));
                link(&outside, &root.join(&path));
            }
        }
        if element.pick != Pick::No && matches!(element.kind, Kind::Tracked { .. }) {
            built.restore_paths.push(path);
        }
    }

    // Last: what a stopped checkout wrote, and the stash applied, in conflict.
    for element in elements {
        let stem = element.stem();
        match element.kind {
            Kind::HalfCheckout { b_changed, .. } => {
                let id = element.id;
                write(&root, &format!("{stem}/a.txt"), &format!("e{id} a\n"));
                write(
                    &root,
                    &format!("{stem}/b.txt"),
                    &if b_changed {
                        format!("e{id} b, changed since\n")
                    } else {
                        format!("e{id} b\n")
                    },
                );
                if element.pick == Pick::Folder {
                    built.half_done.push(format!("{stem}/"));
                } else {
                    built.half_done.push(format!("{stem}/a.txt"));
                    built.half_done.push(format!("{stem}/b.txt"));
                }
            }
            Kind::StashConflict => {
                // Left in conflict, as planned: the counter-review saw it so in 71 cases of 71.
                let _ = ctrlgit_core::ops::stash_apply(root.to_str().expect("UTF-8"), "stash@{0}");
            }
            _ => {}
        }
    }

    match case.rules {
        Some(rules @ (Rules::Changed | Rules::Staged)) => {
            write(&root, ".gitignore", "*.log\nlogs/\n*.secret\n");
            write(&root, RULES_FILE, "ignored by a rule not committed\n");
            if rules == Rules::Staged {
                git(&root, &["add", "--", ".gitignore"]);
            }
        }
        Some(Rules::NewFolder) => {
            write(&root, &format!("{RULES_FOLDER}.gitignore"), ".env\nout/\n");
            write(&root, &format!("{RULES_FOLDER}main.rs"), "new\n");
            write(&root, &format!("{RULES_FOLDER}.env"), "ignored there\n");
            write(&root, &format!("{RULES_FOLDER}out/a.o"), "ignored there\n");
        }
        None => {}
    }

    // In a sparse checkout every git that wrote the index since a file was marked cleared its
    // mark (it was on disk): marked again, as the user's own `update-index` leaves it, with git
    // told to leave the other marks as they are; and the file the patterns leave out written.
    if let Some(sparse) = case.sparse {
        let mut marked: Vec<String> = elements
            .iter()
            .filter(|element| {
                matches!(
                    element.kind,
                    Kind::Tracked {
                        change: Change::SkipWorktree,
                        ..
                    }
                )
            })
            .map(Element::path)
            .collect();
        if sparse.outside {
            write(&root, SPARSE_OUTSIDE, "mine, outside the patterns\n");
            marked.push(SPARSE_OUTSIDE.to_string());
        }
        if !marked.is_empty() {
            let mut args = vec![
                "-c",
                "sparse.expectFilesOutsideOfPatterns=true",
                "update-index",
                "--skip-worktree",
                "--",
            ];
            args.extend(marked.iter().map(String::as_str));
            git(&root, &args);
        }
    }
    built
}

fn case_outside(area: &Path, id: usize) -> PathBuf {
    area.join(format!("outside-e{id}"))
}

/// A link at `at` to the folder `target`; where links need a privilege (Windows), a file that
/// names it.
fn link(target: &Path, at: &Path) {
    fs::create_dir_all(at.parent().expect("a parent")).expect("folders");
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).expect("a link");
    #[cfg(not(unix))]
    fs::write(at, target.to_string_lossy().as_bytes()).expect("a file naming the target");
}

/// Puts the repository at `repo` (two commits, `file` changed by the second, which the parent
/// records) of the element `id` in the state `inside`.
fn put_inside(repo: &Path, inside: Inside, file: &str, id: usize) {
    match inside {
        Inside::AtRecorded => {}
        Inside::OtherCommit => {
            git(repo, &["checkout", "-q", "HEAD~1"]);
        }
        Inside::Work => write(repo, file, &format!("e{id} work inside\n")),
        Inside::Untracked => write(
            repo,
            "untracked-inside.txt",
            &format!("e{id} untracked inside\n"),
        ),
        Inside::IgnoredWhereRecordedHasFile => {
            git(repo, &["checkout", "-q", "HEAD~1"]);
            // The submodule's first commit ignores `cfg`, its second has one: an embedded
            // repository has no such file, an untracked one then.
            write(repo, "cfg", &format!("e{id} my local settings\n"));
        }
        Inside::OtherCommitAndWork => {
            git(repo, &["checkout", "-q", "HEAD~1"]);
            write(repo, file, &format!("e{id} work inside\n"));
        }
        Inside::BrokenGit => {
            let dot_git = repo.join(".git");
            if dot_git.is_dir() {
                fs::remove_file(dot_git.join("HEAD")).expect("lose HEAD");
            } else {
                fs::write(&dot_git, "gitdir: ../no-such-folder\n").expect("a broken .git");
            }
        }
        Inside::LocalCommit => {
            git(repo, &["checkout", "-q", "--detach"]);
            write(repo, file, &format!("e{id} committed inside only\n"));
            // A submodule's clone has no identity of its own (the tests' global file is empty).
            git(
                repo,
                &[
                    "-c",
                    "user.name=CtrlGit Tests",
                    "-c",
                    "user.email=tests@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "-q",
                    "-am",
                    "only HEAD has it",
                ],
            );
        }
    }
}
