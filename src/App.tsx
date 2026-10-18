import { useEffect, useState } from 'react';
import { MenuProvider } from './components/Shared/ContextMenu';
import { TitleBar } from './components/Layout/TitleBar';
import { Sidebar } from './components/Layout/Sidebar';
import { StatusBar } from './components/Layout/StatusBar';
import { GraphView } from './components/Graph/GraphView';
import { CommitDetailView } from './components/Commit/CommitDetailView';
import { CompareViewTab } from './components/Compare/CompareViewTab';
import { ChangesView } from './components/Changes/ChangesView';
import { BlameViewTab } from './components/Blame/BlameViewTab';
import { DiffViewer } from './components/Diff/DiffViewer';
import { InspectorPanel } from './components/Inspector/InspectorPanel';
import { Icon } from './components/Shared/Icon';
import { PreferencesModal } from './components/Preferences/PreferencesModal';
import { useRepository } from './hooks/useRepository';
import { backend, onUiEvent } from './tauri-bridge';
import type { CommitDetail, DiffSource, FileChange } from './shared/protocol';

interface Tab {
  id: string;
  title: string;
  kind: 'graph' | 'changes' | 'compare' | 'commit' | 'blame';
  hash?: string;
  path?: string;
  revision?: string;
  closable: boolean;
}

export function App() {
  const [theme, setTheme] = useState<'dark' | 'light'>('dark');
  const [selectedHash, setSelectedHash] = useState<string | null>(null);
  const [inspectorOpen, setInspectorOpen] = useState<boolean>(true);
  const [preferencesOpen, setPreferencesOpen] = useState<boolean>(false);

  const handleClone = async () => {
    const url = window.prompt('Enter Git repository URL to clone:');
    if (!url || !url.trim()) return;
    const defaultFolder = state?.root ? `${state.root}/../` : '';
    const repoName = url.trim().split('/').pop()?.replace(/\.git$/, '') || 'repository';
    const targetDir = window.prompt('Enter destination folder for cloned repository:', `${defaultFolder}${repoName}`);
    if (!targetDir || !targetDir.trim()) return;
    try {
      const msg = await backend.cloneRepo(url.trim(), targetDir.trim(), true, true);
      alert(msg);
    } catch (err) {
      alert(`Clone failed: ${err}`);
    }
  };

  // Commit detail state for Right Inspector
  const [commitDetail, setCommitDetail] = useState<CommitDetail | null>(null);
  const [loadingCommitDetail, setLoadingCommitDetail] = useState<boolean>(false);

  // Center stage diff state (GitKraken-style: viewing a file diff in place of graph)
  const [selectedDiffFile, setSelectedDiffFile] = useState<{
    file: FileChange;
    source: DiffSource;
  } | null>(null);
  const [diffText, setDiffText] = useState<string>('');
  const [loadingDiff, setLoadingDiff] = useState<boolean>(false);

  // Tabs management
  const [tabs, setTabs] = useState<Tab[]>([
    { id: 'graph', title: 'Graph', kind: 'graph', closable: false },
  ]);
  const [activeTabId, setActiveTabId] = useState<string>('graph');

  // Resizable panel widths (persisted to localStorage)
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    const saved = localStorage.getItem('gitardo:sidebarWidth');
    return saved ? Math.max(180, Math.min(600, parseInt(saved, 10))) : 280;
  });
  const [inspectorWidth, setInspectorWidth] = useState<number>(() => {
    const saved = localStorage.getItem('gitardo:inspectorWidth');
    return saved ? Math.max(260, Math.min(800, parseInt(saved, 10))) : 360;
  });
  const [resizingSidebar, setResizingSidebar] = useState(false);
  const [resizingInspector, setResizingInspector] = useState(false);

  const handleStartResizeSidebar = (e: React.MouseEvent) => {
    e.preventDefault();
    setResizingSidebar(true);
    const startX = e.clientX;
    const startW = sidebarWidth;
    let currentW = startW;

    const onMouseMove = (moveEvent: MouseEvent) => {
      const delta = moveEvent.clientX - startX;
      currentW = Math.max(180, Math.min(600, startW + delta));
      setSidebarWidth(currentW);
    };

    const onMouseUp = () => {
      setResizingSidebar(false);
      document.body.style.cursor = '';
      document.body.style.userSelect = '';
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
      localStorage.setItem('gitardo:sidebarWidth', String(currentW));
    };

    document.body.style.cursor = 'col-resize';
    document.body.style.userSelect = 'none';
    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
  };

  const handleStartResizeInspector = (e: React.MouseEvent) => {
    e.preventDefault();
    setResizingInspector(true);
    const startX = e.clientX;
    const startW = inspectorWidth;
    let currentW = startW;

    const onMouseMove = (moveEvent: MouseEvent) => {
      const delta = startX - moveEvent.clientX;
      currentW = Math.max(260, Math.min(800, startW + delta));
      setInspectorWidth(currentW);
    };

    const onMouseUp = () => {
      setResizingInspector(false);
      document.body.style.cursor = '';
      document.body.style.userSelect = '';
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
      localStorage.setItem('gitardo:inspectorWidth', String(currentW));
    };

    document.body.style.cursor = 'col-resize';
    document.body.style.userSelect = 'none';
    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
  };

  // Repository state and actions hook
  const {
    state,
    loading,
    error,
    refresh,
    selectRepo,
    openFolder,
    sync,
    performAction,
    loadMore,
  } = useRepository();

  // Apply theme to root html element
  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
    document.body.className = `theme-${theme}`;
  }, [theme]);

  // Set default selection when repository loads (GitKraken defaults to WIP if changes exist, else HEAD)
  useEffect(() => {
    if (state && selectedHash === null) {
      if (state.changes > 0) {
        setSelectedHash('WORKTREE');
      } else if (state.head) {
        setSelectedHash(state.head);
      }
    }
  }, [state, selectedHash]);

  // Load commit details whenever selectedHash changes
  useEffect(() => {
    if (!selectedHash || selectedHash === 'WORKTREE') {
      setCommitDetail(null);
      setLoadingCommitDetail(false);
      return;
    }

    let active = true;
    setLoadingCommitDetail(true);

    backend
      .getDetail(selectedHash)
      .then((detail) => {
        if (active) {
          setCommitDetail(detail);
          setLoadingCommitDetail(false);
        }
      })
      .catch((err) => {
        if (active) {
          console.error('Failed to load commit detail:', err);
          setLoadingCommitDetail(false);
        }
      });

    return () => {
      active = false;
    };
  }, [selectedHash]);

  // Reload active diff if state changes (e.g. after stage/unstage)
  useEffect(() => {
    if (selectedDiffFile && state) {
      backend
        .getFileDiff(selectedDiffFile.source, selectedDiffFile.file)
        .then((text) => setDiffText(text))
        .catch(() => {});
    }
  }, [state]);

  // Handle global UI events from menus or bridge
  useEffect(() => {
    return onUiEvent((event) => {
      if (event.type === 'openCommit') {
        setSelectedHash(event.hash);
        setSelectedDiffFile(null);
        setActiveTabId('graph');
      } else if (event.type === 'openCompare') {
        openCompareTab();
      } else if (event.type === 'openChanges') {
        setSelectedHash('WORKTREE');
        setSelectedDiffFile(null);
        setActiveTabId('graph');
      } else if (event.type === 'openBlame') {
        openBlameTab(event.path, event.revision);
      }
    });
  }, [state]);

  const toggleTheme = () => {
    setTheme((prev) => (prev === 'dark' ? 'light' : 'dark'));
  };

  // Center stage file selection handler
  const handleSelectFile = async (file: FileChange, source: DiffSource) => {
    setSelectedDiffFile({ file, source });
    setLoadingDiff(true);
    try {
      const diff = await backend.getFileDiff(source, file);
      setDiffText(diff);
    } catch (err) {
      setDiffText(`Error loading diff: ${err}`);
    } finally {
      setLoadingDiff(false);
    }
  };

  const handleCloseDiff = () => {
    setSelectedDiffFile(null);
  };

  // Staging actions inside active Diff Viewer
  const handleStageActiveDiff = async () => {
    if (!selectedDiffFile) return;
    await backend.stage([selectedDiffFile.file.path]);
    refresh();
    handleSelectFile(selectedDiffFile.file, { kind: 'staged' });
  };

  const handleUnstageActiveDiff = async () => {
    if (!selectedDiffFile) return;
    await backend.unstage([selectedDiffFile.file.path]);
    refresh();
    handleSelectFile(selectedDiffFile.file, { kind: 'unstaged' });
  };

  const handleDiscardActiveDiff = async () => {
    if (!selectedDiffFile) return;
    if (confirm(`Discard changes to ${selectedDiffFile.file.path}?`)) {
      await backend.discard([selectedDiffFile.file.path]);
      refresh();
      setSelectedDiffFile(null);
    }
  };

  const openChangesTab = () => {
    const tabId = 'changes';
    if (!tabs.some((t) => t.id === tabId)) {
      setTabs((prev) => [
        ...prev,
        {
          id: tabId,
          title: 'Changes',
          kind: 'changes',
          closable: true,
        },
      ]);
    }
    setActiveTabId(tabId);
  };

  const openBlameTab = (path: string, revision?: string) => {
    const filename = path.split('/').pop() || path;
    const tabId = `blame-${path}-${revision || 'worktree'}`;
    if (!tabs.some((t) => t.id === tabId)) {
      setTabs((prev) => [
        ...prev,
        {
          id: tabId,
          title: `Blame: ${filename}`,
          kind: 'blame',
          path,
          revision,
          closable: true,
        },
      ]);
    }
    setActiveTabId(tabId);
  };

  const openCommitDetail = (hash: string) => {
    setSelectedHash(hash);
    setSelectedDiffFile(null);
    setActiveTabId('graph');
  };

  const openCompareTab = () => {
    const tabId = 'compare';
    if (!tabs.some((t) => t.id === tabId)) {
      setTabs((prev) => [
        ...prev,
        { id: tabId, title: 'Compare', kind: 'compare', closable: true },
      ]);
    }
    setActiveTabId(tabId);
  };

  const closeTab = (tabId: string, e?: React.MouseEvent) => {
    e?.stopPropagation();
    setTabs((prev) => {
      const filtered = prev.filter((t) => t.id !== tabId);
      if (activeTabId === tabId) {
        setActiveTabId(filtered[filtered.length - 1]?.id ?? 'graph');
      }
      return filtered;
    });
  };

  const activeTab = tabs.find((t) => t.id === activeTabId) ?? tabs[0];

  return (
    <MenuProvider>
      <div className="app-container">
        {/* 1. Desktop Title Bar */}
        <TitleBar
          repoName={state?.name}
          branch={state?.branch ?? null}
          repos={state?.repos ?? []}
          currentRoot={state?.root}
          parentRepo={state?.parentRepo}
          onSelectRepo={selectRepo}
          onOpenFolder={openFolder}
          onClone={handleClone}
          onOpenPreferences={() => setPreferencesOpen(true)}
          onSync={sync}
          onRefresh={refresh}
          loading={loading}
          theme={theme}
          onToggleTheme={toggleTheme}
          inspectorOpen={inspectorOpen}
          onToggleInspector={() => setInspectorOpen((prev) => !prev)}
        />

        {/* 2. Main Workspace Layout: Left Sidebar + Center Stage + Right Inspector */}
        <div className="workspace">
          {/* Left Sidebar */}
          <Sidebar
            width={sidebarWidth}
            state={state}
            onAction={performAction}
            onSelectRepo={selectRepo}
            onSelectCommit={(hash) => {
              setSelectedHash(hash);
              setSelectedDiffFile(null);
              setActiveTabId('graph');
            }}
            selectedCommit={selectedHash}
          />

          {/* Left Resizer Handle */}
          <div
            className={`resizer-handle resizer-left ${resizingSidebar ? 'resizing' : ''}`}
            onMouseDown={handleStartResizeSidebar}
            title="Drag to resize sidebar"
          />

          {/* Center Stage Main Area */}
          <main className="main-area">
            {/* Tab Bar */}
            <div className="tabs-bar">
              {tabs.map((tab) => {
                const isActive = tab.id === activeTabId && !selectedDiffFile;
                return (
                  <div
                    key={tab.id}
                    className={`tab ${isActive ? 'active' : ''}`}
                    onClick={() => {
                      setActiveTabId(tab.id);
                      setSelectedDiffFile(null);
                    }}
                  >
                    <Icon
                      name={
                        tab.kind === 'graph'
                          ? 'list-tree'
                          : tab.kind === 'changes'
                          ? 'git-pull-request'
                          : tab.kind === 'compare'
                          ? 'git-compare'
                          : tab.kind === 'blame'
                          ? 'history'
                          : 'git-commit'
                      }
                      size={13}
                    />
                    <span>{tab.title}</span>
                    {tab.closable && (
                      <span
                        className="tab-close"
                        onClick={(e) => closeTab(tab.id, e)}
                        title="Close tab"
                      >
                        <Icon name="close" size={12} />
                      </span>
                    )}
                  </div>
                );
              })}

              {/* If a diff is currently active, show Diff Tab in tab bar */}
              {selectedDiffFile && (
                <div className="tab active" style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <Icon name="git-pull-request" size={13} />
                  <span className="mono" style={{ maxWidth: 180, overflow: 'hidden', textOverflow: 'ellipsis' }}>
                    {selectedDiffFile.file.path.split('/').pop()}
                  </span>
                  <span
                    className="tab-close"
                    onClick={handleCloseDiff}
                    title="Close diff and return to graph (Esc)"
                  >
                    <Icon name="close" size={12} />
                  </span>
                </div>
              )}

              {/* Quick Jump to WIP / Working Changes */}
              <button
                className={`toolbar-btn ${selectedHash === 'WORKTREE' ? 'primary' : ''}`}
                style={{ height: 26, marginLeft: 6, display: 'flex', alignItems: 'center', gap: 6 }}
                onClick={() => {
                  setSelectedHash('WORKTREE');
                  setSelectedDiffFile(null);
                  setActiveTabId('graph');
                }}
                onDoubleClick={openChangesTab}
                title="Click to view Staging in Right Inspector, Double-click to open full Changes Tab"
                disabled={!state}
              >
                <Icon name="git-pull-request" size={13} />
                <span>Changes</span>
                {state && state.changes > 0 && (
                  <span
                    className="count-badge"
                    style={{
                      background: selectedHash === 'WORKTREE' ? 'rgba(255,255,255,0.25)' : 'var(--accent)',
                      color: '#fff',
                      padding: '1px 5px',
                      borderRadius: 10,
                    }}
                  >
                    {state.changes}
                  </span>
                )}
              </button>

              {/* Open Compare tab button */}
              <button
                className="toolbar-btn icon-only"
                style={{ height: 26, marginLeft: 4 }}
                onClick={openCompareTab}
                title="Open Compare Tab"
                disabled={!state}
              >
                <Icon name="git-compare" size={14} />
              </button>
            </div>

            {/* Active View Content */}
            <div className="view-content">
              {/* Submodule Return Banner */}
              {state?.parentRepo && (
                <div className="banner submodule" role="status">
                  <Icon name="file-submodule" size={14} />
                  <span className="grow">
                    Showing submodule <strong>{state.name}</strong> of <strong>{state.parentRepo.name}</strong>
                    {state.branch ? ` on ${state.branch}` : ''}
                  </span>
                  <button
                    className="toolbar-btn"
                    style={{ background: 'var(--accent)', color: '#fff', fontWeight: 500 }}
                    onClick={() => selectRepo(state.parentRepo!.root)}
                  >
                    Back to {state.parentRepo.name}
                  </button>
                </div>
              )}
              {error && (
                <div
                  style={{
                    background: 'var(--bg-secondary)',
                    color: 'var(--danger)',
                    padding: '8px 16px',
                    borderBottom: '1px solid var(--border)',
                    display: 'flex',
                    alignItems: 'center',
                    gap: 8,
                    fontSize: 'var(--font-size-sm)',
                  }}
                >
                  <Icon name="warning" size={14} />
                  <span>{error}</span>
                </div>
              )}

              {!state && !loading ? (
                <div className="empty">
                  <Icon name="folder" size={40} />
                  <h3 style={{ margin: '8px 0 4px 0' }}>No Repository Opened</h3>
                  <p className="muted" style={{ margin: 0 }}>
                    Open an existing Git repository to view branches, commits, and graph.
                  </p>
                  <button
                    className="toolbar-btn primary"
                    style={{ marginTop: 12 }}
                    onClick={openFolder}
                  >
                    <Icon name="folder" size={14} />
                    <span>Open Repository</span>
                  </button>
                </div>
              ) : selectedDiffFile ? (
                /* GitKraken-Style Diff in Center Stage */
                loadingDiff ? (
                  <div className="empty" style={{ padding: 40 }}>
                    <Icon name="loading" spin size={24} />
                    <div style={{ marginTop: 8 }}>Loading diff for {selectedDiffFile.file.path}...</div>
                  </div>
                ) : (
                  <DiffViewer
                    diffText={diffText}
                    file={selectedDiffFile.file}
                    source={selectedDiffFile.source}
                    onClose={handleCloseDiff}
                    onStage={
                      selectedDiffFile.source &&
                      typeof selectedDiffFile.source === 'object' &&
                      selectedDiffFile.source.kind === 'unstaged'
                        ? handleStageActiveDiff
                        : undefined
                    }
                    onUnstage={
                      selectedDiffFile.source &&
                      typeof selectedDiffFile.source === 'object' &&
                      selectedDiffFile.source.kind === 'staged'
                        ? handleUnstageActiveDiff
                        : undefined
                    }
                    onDiscard={
                      selectedDiffFile.source &&
                      typeof selectedDiffFile.source === 'object' &&
                      (selectedDiffFile.source.kind === 'unstaged' || selectedDiffFile.source.kind === 'conflict')
                        ? handleDiscardActiveDiff
                        : undefined
                    }
                  />
                )
              ) : (
                /* Main Tab Views */
                <>
                  {activeTab.kind === 'graph' && state && (
                    <GraphView
                      state={state}
                      selectedHash={selectedHash}
                      onSelectCommit={(hash) => {
                        setSelectedHash(hash);
                        setSelectedDiffFile(null);
                      }}
                      onOpenCommitDetail={(hash) => {
                        setSelectedHash(hash);
                        setSelectedDiffFile(null);
                      }}
                      onOpenChanges={() => {
                        setSelectedHash('WORKTREE');
                        setSelectedDiffFile(null);
                      }}
                      onLoadMore={loadMore}
                      onAction={performAction}
                    />
                  )}

                  {activeTab.kind === 'changes' && state && (
                    <ChangesView
                      state={state}
                      onRefresh={refresh}
                      onOpenCommitDetail={openCommitDetail}
                    />
                  )}

                  {activeTab.kind === 'commit' && activeTab.hash && (
                    <CommitDetailView
                      hash={activeTab.hash}
                      onClose={() => closeTab(activeTab.id)}
                    />
                  )}

                  {activeTab.kind === 'compare' && state && (
                    <CompareViewTab
                      state={state}
                      onClose={() => closeTab(activeTab.id)}
                    />
                  )}

                  {activeTab.kind === 'blame' && activeTab.path && (
                    <BlameViewTab
                      path={activeTab.path}
                      revision={activeTab.revision}
                      onClose={() => closeTab(activeTab.id)}
                      onOpenCommitDetail={openCommitDetail}
                    />
                  )}
                </>
              )}
            </div>
          </main>

          {/* Right Resizer Handle */}
          {inspectorOpen && state && (
            <div
              className={`resizer-handle resizer-right ${resizingInspector ? 'resizing' : ''}`}
              onMouseDown={handleStartResizeInspector}
              title="Drag to resize inspector"
            />
          )}

          {/* Right Inspector Panel (GitKraken Commit Details / WIP Staging & Commit Box) */}
          {inspectorOpen && state && (
            <InspectorPanel
              width={inspectorWidth}
              state={state}
              selectedHash={selectedHash}
              commitDetail={commitDetail}
              loadingCommitDetail={loadingCommitDetail}
              selectedFile={selectedDiffFile}
              onSelectFile={handleSelectFile}
              onCloseCommit={() => {
                setSelectedHash(null);
                setSelectedDiffFile(null);
              }}
              onRefresh={refresh}
            />
          )}
        </div>

        {/* 3. Desktop Status Bar */}
        <StatusBar state={state} loading={loading} onRefresh={refresh} />

        {preferencesOpen && (
          <PreferencesModal state={state} onClose={() => setPreferencesOpen(false)} />
        )}
      </div>
    </MenuProvider>
  );
}

export default App;
