import { useEffect, useState } from 'react';
import type { Comparison, FileChange, RepoState } from '../../shared/protocol';
import { backend } from '../../tauri-bridge';
import { Icon } from '../Shared/Icon';
import { DiffViewer } from '../Diff/DiffViewer';

interface CompareViewTabProps {
  state: RepoState;
  onClose?: () => void;
}

export function CompareViewTab({ state, onClose }: CompareViewTabProps) {
  const [fromRef, setFromRef] = useState<string>(
    state.branches[1]?.name || (state.remotes[0] ? `${state.remotes[0]}/main` : 'HEAD~1')
  );
  const [toRef, setToRef] = useState<string>(state.branch || 'HEAD');
  const [comparison, setComparison] = useState<Comparison | null>(null);
  const [loading, setLoading] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedFile, setSelectedFile] = useState<FileChange | null>(null);
  const [diffText, setDiffText] = useState<string>('');
  const [loadingDiff, setLoadingDiff] = useState<boolean>(false);

  const runCompare = async () => {
    if (!fromRef || !toRef) return;
    try {
      setLoading(true);
      setError(null);
      setSelectedFile(null);
      const result = await backend.getComparison(fromRef, toRef);
      setComparison(result);
    } catch (err) {
      console.error('Failed to run comparison:', err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    runCompare();
  }, [fromRef, toRef]);

  useEffect(() => {
    if (!selectedFile) {
      setDiffText('');
      return;
    }
    let active = true;
    setLoadingDiff(true);

    backend
      .getFileDiff({ kind: 'compare', from: fromRef, to: toRef }, selectedFile)
      .then((diff) => {
        if (active) {
          setDiffText(diff);
          setLoadingDiff(false);
        }
      })
      .catch((err) => {
        console.error('Failed to get compare diff:', err);
        if (active) {
          setDiffText(`Error loading comparison diff: ${err}`);
          setLoadingDiff(false);
        }
      });

    return () => {
      active = false;
    };
  }, [selectedFile, fromRef, toRef]);

  const swap = () => {
    const temp = fromRef;
    setFromRef(toRef);
    setToRef(temp);
  };

  const allRefs = [
    ...state.branches.map((b) => b.name),
    ...state.remoteBranches.map((rb) => rb.name),
    ...state.tags.map((t) => t.name),
  ];

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        padding: 20,
        gap: 16,
        overflowY: 'auto',
      }}
    >
      {/* Compare Header Controls */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          borderBottom: '1px solid var(--border)',
          paddingBottom: 12,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{ fontSize: 'var(--font-size-sm)', color: 'var(--text-muted)' }}>From:</span>
            <input
              list="refs-list"
              value={fromRef}
              onChange={(e) => setFromRef(e.target.value)}
              style={{ width: 180 }}
            />
          </div>

          <button className="toolbar-btn icon-only" onClick={swap} title="Swap comparison sides">
            <Icon name="arrow-swap" size={14} />
          </button>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{ fontSize: 'var(--font-size-sm)', color: 'var(--text-muted)' }}>To:</span>
            <input
              list="refs-list"
              value={toRef}
              onChange={(e) => setToRef(e.target.value)}
              style={{ width: 180 }}
            />
          </div>

          <datalist id="refs-list">
            {allRefs.map((r) => (
              <option key={r} value={r} />
            ))}
          </datalist>

          <button className="toolbar-btn primary" onClick={runCompare} disabled={loading}>
            <Icon name={loading ? 'loading' : 'git-compare'} spin={loading} size={14} />
            <span>Compare</span>
          </button>
        </div>

        {onClose && (
          <button className="toolbar-btn icon-only" onClick={onClose} title="Close compare tab">
            <Icon name="close" size={14} />
          </button>
        )}
      </div>

      {/* Comparison Results */}
      {error && (
        <div style={{ color: 'var(--danger)', padding: 12, background: 'var(--bg-secondary)', borderRadius: 4 }}>
          {error}
        </div>
      )}

      {loading && (
        <div className="empty" style={{ flex: 1 }}>
          <Icon name="loading" spin size={24} />
          <div>Comparing revisions...</div>
        </div>
      )}

      {!loading && comparison && (
        <div style={{ display: 'flex', flex: 1, gap: 16, minHeight: 0, overflow: 'hidden' }}>
          {/* Left panel: File list */}
          <div
            style={{
              width: 320,
              minWidth: 260,
              display: 'flex',
              flexDirection: 'column',
              background: 'var(--bg-secondary)',
              borderRadius: 4,
              border: '1px solid var(--border)',
              overflow: 'hidden',
            }}
          >
            <div
              style={{
                padding: '8px 12px',
                fontWeight: 600,
                fontSize: 'var(--font-size-sm)',
                borderBottom: '1px solid var(--border)',
                display: 'flex',
                justifyContent: 'space-between',
              }}
            >
              <span>Changed Files</span>
              <span className="count-badge">{comparison.files.length}</span>
            </div>

            <div style={{ flex: 1, overflowY: 'auto' }}>
              {comparison.files.length === 0 ? (
                <div className="empty" style={{ padding: 24 }}>
                  <Icon name="check" size={20} />
                  <div>No differences found.</div>
                </div>
              ) : (
                comparison.files.map((file) => {
                  const isSelected = selectedFile?.path === file.path;
                  return (
                    <div
                      key={file.path}
                      onClick={() => setSelectedFile(file)}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        padding: '6px 12px',
                        borderBottom: '1px solid var(--border-subtle)',
                        fontSize: 'var(--font-size-sm)',
                        gap: 8,
                        cursor: 'pointer',
                        background: isSelected ? 'var(--bg-selected)' : undefined,
                        color: isSelected ? '#ffffff' : undefined,
                      }}
                    >
                      <span
                        className="mono"
                        style={{
                          fontWeight: 700,
                          width: 16,
                          color:
                            file.status === 'A'
                              ? 'var(--success)'
                              : file.status === 'D'
                              ? 'var(--danger)'
                              : 'var(--warning)',
                        }}
                      >
                        {file.status}
                      </span>
                      <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {file.path}
                      </span>
                    </div>
                  );
                })
              )}
            </div>
          </div>

          {/* Right panel: Diff Viewer */}
          <div
            style={{
              flex: 1,
              display: 'flex',
              flexDirection: 'column',
              borderRadius: 4,
              border: '1px solid var(--border)',
              overflow: 'hidden',
              background: 'var(--bg-primary)',
            }}
          >
            {selectedFile ? (
              loadingDiff ? (
                <div className="empty" style={{ height: '100%' }}>
                  <Icon name="loading" spin size={24} />
                  <div>Loading comparison diff...</div>
                </div>
              ) : (
                <DiffViewer
                  diffText={diffText}
                  file={selectedFile}
                  source={{ kind: 'compare', from: fromRef, to: toRef }}
                  onClose={() => setSelectedFile(null)}
                />
              )
            ) : (
              <div className="empty" style={{ height: '100%' }}>
                <Icon name="git-compare" size={32} />
                <div>Select a changed file to view differences</div>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
