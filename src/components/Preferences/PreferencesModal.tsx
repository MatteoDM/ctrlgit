import { useState, useEffect } from 'react';
import type { GitardoPreferences, RepoState } from '../../shared/protocol';
import { Icon } from '../Shared/Icon';
import { CustomSelect } from '../Shared/CustomSelect';
import { backend } from '../../tauri-bridge';

interface Props {
  state: RepoState | null;
  onClose(): void;
}

type TabId = 'submodules' | 'clone' | 'graph' | 'git' | 'diff';

const DEFAULT_PREFS: GitardoPreferences = {
  submodulesUpdateOnCheckout: true,
  submodulesUpdateInBackground: true,
  submodulesRecurse: true,
  submodulesShowStatusBadges: true,
  cloneRecurseSubmodules: true,
  cloneInBackground: true,
  cloneDefaultFolder: '',
  graphBranchLabelColors: true,
  pullRebase: true,
  pullAutostash: true,
  branchesOpenIn: 'checkout',
  commandPreview: 'none',
  conflictsAutoResolve: false,
  flowDiffCollapseUnchanged: true,
  blameEnabled: false,
  fileBlameEveryFile: false,
  fileBlameAgeEnabled: true,
  diffStyle: 'unified',
  cherryPickPromptConfirmation: true,
};

export function PreferencesModal({ state, onClose }: Props) {
  const [activeTab, setActiveTab] = useState<TabId>('submodules');
  const [prefs, setPrefs] = useState<GitardoPreferences>(() => state?.preferences ?? DEFAULT_PREFS);

  useEffect(() => {
    backend.getAppConfig().then((cfg) => {
      if (cfg) {
        setPrefs((prev) => ({
          ...prev,
          submodulesUpdateOnCheckout: cfg['gitardo.submodules.updateOnCheckout'] ?? prev.submodulesUpdateOnCheckout,
          submodulesUpdateInBackground: cfg['gitardo.submodules.updateInBackground'] ?? prev.submodulesUpdateInBackground,
          submodulesRecurse: cfg['gitardo.submodules.recurse'] ?? prev.submodulesRecurse,
          submodulesShowStatusBadges: cfg['gitardo.submodules.showStatusBadges'] ?? prev.submodulesShowStatusBadges,
          cloneRecurseSubmodules: cfg['gitardo.clone.recurseSubmodules'] ?? prev.cloneRecurseSubmodules,
          cloneInBackground: cfg['gitardo.clone.inBackground'] ?? prev.cloneInBackground,
          cloneDefaultFolder: cfg['gitardo.clone.defaultFolder'] ?? prev.cloneDefaultFolder,
          graphBranchLabelColors: cfg['gitardo.graph.branchLabelColors'] ?? prev.graphBranchLabelColors,
          pullRebase: cfg['gitardo.pull.rebase'] ?? prev.pullRebase,
          pullAutostash: cfg['gitardo.pull.autostash'] ?? prev.pullAutostash,
          branchesOpenIn: cfg['gitardo.branches.openIn'] ?? prev.branchesOpenIn,
          conflictsAutoResolve: cfg['gitardo.conflicts.autoResolve'] ?? prev.conflictsAutoResolve,
          flowDiffCollapseUnchanged: cfg['gitardo.flowDiff.collapseUnchanged'] ?? prev.flowDiffCollapseUnchanged,
          blameEnabled: cfg['gitardo.blame.enabled'] ?? prev.blameEnabled,
          fileBlameEveryFile: cfg['gitardo.fileBlame.everyFile'] ?? prev.fileBlameEveryFile,
          fileBlameAgeEnabled: cfg['gitardo.fileBlame.age.enabled'] ?? prev.fileBlameAgeEnabled,
          diffStyle: cfg['gitardo.diff.style'] ?? prev.diffStyle,
          cherryPickPromptConfirmation: cfg['gitardo.cherryPick.promptConfirmation'] ?? prev.cherryPickPromptConfirmation,
        }));
      }
    }).catch(console.error);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  const update = <K extends keyof GitardoPreferences>(key: K, configKey: string, value: GitardoPreferences[K]) => {
    setPrefs((prev) => ({ ...prev, [key]: value }));
    backend.setAppConfigKey(configKey, value).catch(console.error);
  };

  return (
    <div className="preferences-backdrop" onClick={onClose} role="dialog" aria-modal="true" aria-label="Gitardo Preferences">
      <div className="preferences-modal" onClick={(e) => e.stopPropagation()}>
        <div className="preferences-header">
          <div className="title">
            <Icon name="gear" />
            <span>Gitardo Preferences</span>
          </div>
          <button className="button icon close" onClick={onClose} aria-label="Close" title="Close (Escape)">
            <Icon name="close" />
          </button>
        </div>

        <div className="preferences-body">
          <div className="preferences-tabs" role="tablist">
            <button
              className={`tab-btn${activeTab === 'submodules' ? ' active' : ''}`}
              role="tab"
              aria-selected={activeTab === 'submodules'}
              onClick={() => setActiveTab('submodules')}
            >
              <Icon name="file-submodule" />
              <span>Submodules</span>
            </button>
            <button
              className={`tab-btn${activeTab === 'clone' ? ' active' : ''}`}
              role="tab"
              aria-selected={activeTab === 'clone'}
              onClick={() => setActiveTab('clone')}
            >
              <Icon name="repo-clone" />
              <span>Clone</span>
            </button>
            <button
              className={`tab-btn${activeTab === 'graph' ? ' active' : ''}`}
              role="tab"
              aria-selected={activeTab === 'graph'}
              onClick={() => setActiveTab('graph')}
            >
              <Icon name="git-branch" />
              <span>Graph &amp; Labels</span>
            </button>
            <button
              className={`tab-btn${activeTab === 'git' ? ' active' : ''}`}
              role="tab"
              aria-selected={activeTab === 'git'}
              onClick={() => setActiveTab('git')}
            >
              <Icon name="repo-pull" />
              <span>Git &amp; Sync</span>
            </button>
            <button
              className={`tab-btn${activeTab === 'diff' ? ' active' : ''}`}
              role="tab"
              aria-selected={activeTab === 'diff'}
              onClick={() => setActiveTab('diff')}
            >
              <Icon name="diff" />
              <span>Diff &amp; Blame</span>
            </button>
          </div>

          <div className="preferences-content">
            {activeTab === 'submodules' && (
              <div className="tab-pane">
                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-submodule-checkout">Update submodules on branch checkout</label>
                    <span className="pref-desc">
                      Automatically runs submodule update when switching branches or checking out commits.
                    </span>
                  </div>
                  <input
                    id="pref-submodule-checkout"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.submodulesUpdateOnCheckout}
                    onChange={(e) => update('submodulesUpdateOnCheckout', 'submodules.updateOnCheckout', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-submodule-bg">Run submodule update in background</label>
                    <span className="pref-desc">
                      Executes recursive submodule updates asynchronously in the background so you can immediately continue working without UI blocking.
                    </span>
                  </div>
                  <input
                    id="pref-submodule-bg"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.submodulesUpdateInBackground}
                    onChange={(e) => update('submodulesUpdateInBackground', 'submodules.updateInBackground', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-submodule-recurse">Recursive submodule update (--recursive)</label>
                    <span className="pref-desc">
                      Recursively update nested submodules inside submodules.
                    </span>
                  </div>
                  <input
                    id="pref-submodule-recurse"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.submodulesRecurse}
                    onChange={(e) => update('submodulesRecurse', 'submodules.recurse', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-submodule-badges">Show submodule status badges</label>
                    <span className="pref-desc">
                      Show green badge when submodule is anchored to the recorded commit, and yellow badge with commit counts (+N / -N) when ahead or behind.
                    </span>
                  </div>
                  <input
                    id="pref-submodule-badges"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.submodulesShowStatusBadges}
                    onChange={(e) => update('submodulesShowStatusBadges', 'submodules.showStatusBadges', e.target.checked)}
                  />
                </div>
              </div>
            )}

            {activeTab === 'clone' && (
              <div className="tab-pane">
                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-clone-recurse">Recurse submodules when cloning (--recurse-submodules)</label>
                    <span className="pref-desc">
                      Automatically clone and initialize all submodules recursively when cloning any repository.
                    </span>
                  </div>
                  <input
                    id="pref-clone-recurse"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.cloneRecurseSubmodules}
                    onChange={(e) => update('cloneRecurseSubmodules', 'clone.recurseSubmodules', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-clone-bg">Clone in background</label>
                    <span className="pref-desc">
                      Perform repository clones in background without blocking the UI.
                    </span>
                  </div>
                  <input
                    id="pref-clone-bg"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.cloneInBackground}
                    onChange={(e) => update('cloneInBackground', 'clone.inBackground', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-clone-folder">Default clone destination folder</label>
                    <span className="pref-desc">
                      Parent directory where cloned repositories are saved. If empty, a folder picker appears.
                    </span>
                  </div>
                  <input
                    id="pref-clone-folder"
                    type="text"
                    className="pref-input"
                    placeholder="/path/to/projects"
                    value={prefs.cloneDefaultFolder}
                    onChange={(e) => update('cloneDefaultFolder', 'clone.defaultFolder', e.target.value)}
                  />
                </div>
              </div>
            )}

            {activeTab === 'graph' && (
              <div className="tab-pane">
                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-branch-colors">Match branch label colors with graph lane</label>
                    <span className="pref-desc">
                      Color branch badges and sidebar bullets with the distinct color of their branch line in the git graph.
                    </span>
                  </div>
                  <input
                    id="pref-branch-colors"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.graphBranchLabelColors}
                    onChange={(e) => update('graphBranchLabelColors', 'graph.branchLabelColors', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-branches-open">Double-click on branch opens in</label>
                    <span className="pref-desc">
                      Whether double-clicking a branch checks it out in the current window or opens its worktree.
                    </span>
                  </div>
                  <CustomSelect
                    value={prefs.branchesOpenIn}
                    onChange={(val) => update('branchesOpenIn', 'branches.openIn', val as 'checkout' | 'worktree')}
                    options={[
                      { value: 'checkout', label: 'Checkout in this window' },
                      { value: 'worktree', label: 'Open worktree' },
                    ]}
                    style={{ minWidth: 220 }}
                  />
                </div>
              </div>
            )}

            {activeTab === 'git' && (
              <div className="tab-pane">
                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-pull-rebase">Pull with rebase</label>
                    <span className="pref-desc">
                      Rebase local commits on top of incoming commits when pulling (git pull --rebase).
                    </span>
                  </div>
                  <input
                    id="pref-pull-rebase"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.pullRebase}
                    onChange={(e) => update('pullRebase', 'pull.rebase', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-pull-autostash">Pull with autostash</label>
                    <span className="pref-desc">
                      Automatically stash uncommitted changes before pulling and re-apply them afterwards.
                    </span>
                  </div>
                  <input
                    id="pref-pull-autostash"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.pullAutostash}
                    onChange={(e) => update('pullAutostash', 'pull.autostash', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-conflicts-auto">Auto-resolve trivial merge conflicts</label>
                    <span className="pref-desc">
                      Offer to resolve whitespace and non-overlapping conflicts automatically.
                    </span>
                  </div>
                  <input
                    id="pref-conflicts-auto"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.conflictsAutoResolve}
                    onChange={(e) => update('conflictsAutoResolve', 'conflicts.autoResolve', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-cherry-pick-prompt">Prompt confirmation on multi-commit cherry-pick</label>
                    <span className="pref-desc">
                      Show a confirmation prompt with commit count before cherry-picking multiple commits onto the current branch.
                    </span>
                  </div>
                  <input
                    id="pref-cherry-pick-prompt"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.cherryPickPromptConfirmation ?? true}
                    onChange={(e) => update('cherryPickPromptConfirmation', 'cherryPick.promptConfirmation', e.target.checked)}
                  />
                </div>
              </div>
            )}

            {activeTab === 'diff' && (
              <div className="tab-pane">
                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-diff-default-style">Default diff view style</label>
                    <span className="pref-desc">
                      Choose the default presentation style for file diffs across all views: Unified single column or Side-by-Side split columns.
                    </span>
                  </div>
                  <CustomSelect
                    value={prefs.diffStyle ?? 'unified'}
                    onChange={(val) => {
                      update('diffStyle', 'diff.style', val as 'unified' | 'split');
                      localStorage.setItem('gitardo:diffStyle', val);
                    }}
                    options={[
                      { value: 'unified', label: 'Unified' },
                      { value: 'split', label: 'Side-by-Side (Split)' },
                    ]}
                    style={{ minWidth: 220 }}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-diff-collapse">Flow Diff: Collapse unchanged lines</label>
                    <span className="pref-desc">
                      Folds long sections of unchanged lines in Flow Diff, preserving context around changes.
                    </span>
                  </div>
                  <input
                    id="pref-diff-collapse"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.flowDiffCollapseUnchanged}
                    onChange={(e) => update('flowDiffCollapseUnchanged', 'flowDiff.collapseUnchanged', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-blame-inline">Inline blame</label>
                    <span className="pref-desc">
                      Show commit details and author inline beside active editor lines.
                    </span>
                  </div>
                  <input
                    id="pref-blame-inline"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.blameEnabled}
                    onChange={(e) => update('blameEnabled', 'blame.enabled', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-blame-every">File blame on every file</label>
                    <span className="pref-desc">
                      Automatically activate file blame gutter in every file that is opened.
                    </span>
                  </div>
                  <input
                    id="pref-blame-every"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.fileBlameEveryFile}
                    onChange={(e) => update('fileBlameEveryFile', 'fileBlame.everyFile', e.target.checked)}
                  />
                </div>

                <div className="pref-row">
                  <div className="pref-info">
                    <label className="pref-title" htmlFor="pref-blame-age">Color blame lines by commit age</label>
                    <span className="pref-desc">
                      Color-code blame lines from recent changes to older changes.
                    </span>
                  </div>
                  <input
                    id="pref-blame-age"
                    type="checkbox"
                    className="pref-toggle"
                    checked={prefs.fileBlameAgeEnabled}
                    onChange={(e) => update('fileBlameAgeEnabled', 'fileBlame.age.enabled', e.target.checked)}
                  />
                </div>
              </div>
            )}
          </div>
        </div>

        <div className="preferences-footer">
          <span className="saved-hint">
            <Icon name="check" /> Settings are saved automatically
          </span>
          <button className="button done-btn" onClick={onClose}>Done</button>
        </div>
      </div>
    </div>
  );
}
