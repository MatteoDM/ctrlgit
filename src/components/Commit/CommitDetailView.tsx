import { useEffect, useState } from 'react';
import type { CommitDetail, FileChange, FilePatch } from '../../shared/protocol';
import { fullDate, relativeTime, shortHash } from '../../utils/format';
import { backend, emitUiEvent } from '../../tauri-bridge';
import { Icon } from '../Shared/Icon';
import { DiffViewer } from '../Diff/DiffViewer';

interface CommitDetailViewProps {
  hash: string;
  onClose?: () => void;
}

export function CommitDetailView({ hash, onClose }: CommitDetailViewProps) {
  const [detail, setDetail] = useState<CommitDetail | null>(null);
  const [patches, setPatches] = useState<FilePatch[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [copied, setCopied] = useState(false);
  const [selectedFile, setSelectedFile] = useState<FileChange | null>(null);
  const [diffText, setDiffText] = useState<string>('');
  const [loadingDiff, setLoadingDiff] = useState<boolean>(false);

  useEffect(() => {
    let active = true;
    setLoading(true);

    Promise.all([backend.getDetail(hash), backend.getPatch(hash)])
      .then(([det, patchList]) => {
        if (active) {
          setDetail(det);
          setPatches(patchList);
          setLoading(false);
        }
      })
      .catch((err) => {
        console.error('Failed to load commit detail:', err);
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, [hash]);

  useEffect(() => {
    if (!selectedFile) {
      setDiffText('');
      return;
    }
    let active = true;
    setLoadingDiff(true);

    backend
      .getFileDiff(
        { kind: 'commit', hash, parent: detail?.parents?.[0] || null },
        selectedFile
      )
      .then((diff) => {
        if (active) {
          setDiffText(diff);
          setLoadingDiff(false);
        }
      })
      .catch((err) => {
        console.error('Failed to load file diff:', err);
        if (active) {
          setDiffText(`Error loading diff: ${err}`);
          setLoadingDiff(false);
        }
      });

    return () => {
      active = false;
    };
  }, [hash, selectedFile, detail]);

  const copyHash = async () => {
    await backend.copy(hash);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  if (loading) {
    return (
      <div className="empty" style={{ height: '100%' }}>
        <Icon name="loading" spin size={24} />
        <div>Loading commit details...</div>
      </div>
    );
  }

  if (!detail) {
    return (
      <div className="empty" style={{ height: '100%' }}>
        <Icon name="warning" size={24} />
        <div>Failed to load details for commit {shortHash(hash)}.</div>
      </div>
    );
  }

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        overflowY: 'auto',
        padding: 20,
        gap: 16,
      }}
    >
      {/* Header bar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'flex-start',
          justifyContent: 'space-between',
          borderBottom: '1px solid var(--border)',
          paddingBottom: 12,
        }}
      >
        <div>
          <h2 style={{ margin: '0 0 6px 0', fontSize: 'var(--font-size-lg)' }}>
            {detail.subject}
          </h2>
          <div style={{ display: 'flex', alignItems: 'center', gap: 12, fontSize: 'var(--font-size-sm)', color: 'var(--text-muted)' }}>
            <span>
              <strong>{detail.author}</strong> authored {relativeTime(detail.date)} ({fullDate(detail.date)})
            </span>
            {detail.parents.length > 1 && (
              <span className="count-badge" style={{ background: 'var(--accent)', color: '#fff', fontSize: 10, padding: '1px 6px' }}>
                Merge Commit ({detail.parents.map((p) => shortHash(p)).join(' + ')})
              </span>
            )}
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <button
                className="toolbar-btn"
                onClick={async () => {
                  const newMsg = window.prompt('Reword commit message:', detail.subject);
                  if (!newMsg || !newMsg.trim() || newMsg.trim() === detail.subject) return;
                  try {
                    await backend.rewordCommit(hash, newMsg.trim());
                    const updated = await backend.getDetail(hash);
                    if (updated) setDetail(updated);
                    backend.refresh();
                  } catch (err) {
                    alert(`Could not reword commit: ${err}`);
                  }
                }}
                title="Reword commit message"
              >
                <Icon name="edit" size={12} />
                <span>Reword</span>
              </button>
              <button
                className="toolbar-btn"
                onClick={copyHash}
                title="Copy full SHA"
              >
                <Icon name="copy" size={12} />
                <span className="mono">{copied ? 'Copied!' : shortHash(hash)}</span>
              </button>
            </div>
          </div>
        </div>

        {onClose && (
          <button className="toolbar-btn icon-only" onClick={onClose} title="Close detail view">
            <Icon name="close" size={14} />
          </button>
        )}
      </div>

      {/* Commit body */}
      {detail.body && (
        <div
          style={{
            background: 'var(--bg-secondary)',
            padding: 12,
            borderRadius: 4,
            border: '1px solid var(--border-subtle)',
            whiteSpace: 'pre-wrap',
            fontFamily: 'var(--font-mono)',
            fontSize: 'var(--font-size-sm)',
          }}
        >
          {detail.body}
        </div>
      )}

      {/* Changed Files */}
      <div>
        <h3 style={{ margin: '0 0 8px 0', fontSize: 'var(--font-size-base)' }}>
          Changed Files ({detail.files.length})
        </h3>

        <div
          style={{
            background: 'var(--bg-secondary)',
            borderRadius: 4,
            border: '1px solid var(--border)',
            overflow: 'hidden',
          }}
        >
          {detail.files.map((file) => {
            const patch = patches?.find((p) => p.file.path === file.path);
            const isSelected = selectedFile?.path === file.path;

            return (
              <div
                key={file.path}
                className={isSelected ? 'selected' : ''}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '6px 12px',
                  borderBottom: '1px solid var(--border-subtle)',
                  fontSize: 'var(--font-size-sm)',
                  cursor: 'pointer',
                  background: isSelected ? 'var(--bg-selected)' : undefined,
                  color: isSelected ? '#ffffff' : undefined,
                }}
                onClick={() => setSelectedFile(isSelected ? null : file)}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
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
                  <span className="mono">{file.path}</span>
                  {file.oldPath && <span className="muted mono">← {file.oldPath}</span>}
                </div>

                <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                  {patch && (
                    <div style={{ display: 'flex', gap: 8, fontSize: 'var(--font-size-xs)' }}>
                      {patch.added > 0 && (
                        <span style={{ color: 'var(--success)' }}>+{patch.added}</span>
                      )}
                      {patch.removed > 0 && (
                        <span style={{ color: 'var(--danger)' }}>-{patch.removed}</span>
                      )}
                    </div>
                  )}
                  {file.status !== 'D' && (
                    <button
                      className="toolbar-btn icon-only"
                      style={{ height: 22, width: 22, padding: 0 }}
                      title="View file blame"
                      onClick={(e) => {
                        e.stopPropagation();
                        emitUiEvent({ type: 'openBlame', path: file.path, revision: hash });
                      }}
                    >
                      <Icon name="history" size={12} />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Embedded File Diff */}
      {selectedFile && (
        <div style={{ marginTop: 8, border: '1px solid var(--border)', borderRadius: 4, overflow: 'hidden' }}>
          {loadingDiff ? (
            <div className="empty" style={{ padding: 24 }}>
              <Icon name="loading" spin size={20} />
              <div>Loading diff...</div>
            </div>
          ) : (
            <DiffViewer
              diffText={diffText}
              file={selectedFile}
              onClose={() => setSelectedFile(null)}
            />
          )}
        </div>
      )}
    </div>
  );
}
