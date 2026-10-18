import { useEffect, useRef, useState } from 'react';
import { Icon } from '../Shared/Icon';
import { backend } from '../../tauri-bridge';
import { shortHash } from '../../utils/format';

function ActionSelector({
  action,
  onChange,
}: {
  action: 'pick' | 'reword' | 'drop';
  onChange: (action: 'pick' | 'reword' | 'drop') => void;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const handleClick = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    window.addEventListener('mousedown', handleClick);
    return () => window.removeEventListener('mousedown', handleClick);
  }, [open]);

  const config = {
    pick: { label: 'Pick', bg: 'rgba(63, 182, 139, 0.2)', border: '#3fb68b', color: '#89d185' },
    reword: { label: 'Reword', bg: 'rgba(229, 161, 58, 0.2)', border: '#e5a13a', color: '#e5a13a' },
    drop: { label: 'Drop', bg: 'rgba(241, 76, 76, 0.2)', border: '#f14c4c', color: '#f14c4c' },
  }[action];

  return (
    <div ref={ref} style={{ position: 'relative', display: 'inline-block' }}>
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          padding: '3px 8px',
          fontSize: 'var(--font-size-xs)',
          fontWeight: 700,
          borderRadius: 4,
          cursor: 'pointer',
          border: `1px solid ${config.border}`,
          background: config.bg,
          color: config.color,
          outline: 'none',
        }}
      >
        <span>{config.label}</span>
        <Icon name={open ? 'chevron-up' : 'chevron-down'} size={10} />
      </button>

      {open && (
        <div
          style={{
            position: 'absolute',
            top: 'calc(100% + 4px)',
            left: 0,
            zIndex: 10001,
            background: 'var(--bg-secondary)',
            border: '1px solid var(--border)',
            borderRadius: 4,
            boxShadow: '0 6px 18px rgba(0, 0, 0, 0.5)',
            display: 'flex',
            flexDirection: 'column',
            overflow: 'hidden',
            minWidth: 105,
          }}
        >
          {(['pick', 'reword', 'drop'] as const).map((act) => {
            const itemConf = {
              pick: { label: 'Pick', color: '#89d185' },
              reword: { label: 'Reword', color: '#e5a13a' },
              drop: { label: 'Drop', color: '#f14c4c' },
            }[act];
            return (
              <div
                key={act}
                onClick={() => {
                  onChange(act);
                  setOpen(false);
                }}
                className="custom-select-item"
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  padding: '6px 12px',
                  fontSize: 'var(--font-size-xs)',
                  fontWeight: 600,
                  cursor: 'pointer',
                  color: itemConf.color,
                  background: act === action ? 'var(--bg-selected)' : undefined,
                }}
              >
                <span>{itemConf.label}</span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

export interface CherryPickCandidate {
  hash: string;
  subject: string;
  author: string;
  date?: number;
  parents?: string[];
}

export interface CherryPickItemState {
  hash: string;
  originalSubject: string;
  author: string;
  action: 'pick' | 'reword' | 'drop';
  message: string;
}

interface InteractiveCherryPickModalProps {
  commits: CherryPickCandidate[];
  targetBranch: string;
  targetHash?: string;
  repoName?: string;
  onClose: () => void;
  onSuccess: () => void;
}

export function InteractiveCherryPickModal({
  commits,
  targetBranch,
  targetHash,
  repoName,
  onClose,
  onSuccess,
}: InteractiveCherryPickModalProps) {
  // Sort oldest to newest by default for sequential patch application
  const [items, setItems] = useState<CherryPickItemState[]>(() => {
    // If commits are passed newest-first (standard graph order), reverse to oldest-first
    const list = [...commits];
    return list.map((c) => ({
      hash: c.hash,
      originalSubject: c.subject,
      author: c.author,
      action: 'pick' as const,
      message: c.subject,
    }));
  });

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Close on Escape
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [onClose]);

  const setItemAction = (index: number, action: 'pick' | 'reword' | 'drop') => {
    setItems((prev) => {
      const next = [...prev];
      next[index] = { ...next[index], action };
      return next;
    });
  };

  const setItemMessage = (index: number, message: string) => {
    setItems((prev) => {
      const next = [...prev];
      next[index] = { ...next[index], message };
      return next;
    });
  };

  const moveItem = (index: number, direction: 'up' | 'down') => {
    setItems((prev) => {
      const targetIndex = direction === 'up' ? index - 1 : index + 1;
      if (targetIndex < 0 || targetIndex >= prev.length) return prev;
      const next = [...prev];
      const temp = next[index];
      next[index] = next[targetIndex];
      next[targetIndex] = temp;
      return next;
    });
  };

  const activeCount = items.filter((it) => it.action !== 'drop').length;

  const handleExecute = async () => {
    if (activeCount === 0) return;
    try {
      setLoading(true);
      setError(null);
      const payload = items.map((it) => ({
        hash: it.hash,
        action: it.action,
        message: it.action === 'reword' ? it.message : undefined,
      }));
      await backend.interactiveCherryPick(payload);
      await backend.refresh();
      onSuccess();
      onClose();
    } catch (err) {
      console.error('Interactive cherry-pick failed:', err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="preferences-backdrop" onClick={onClose} role="dialog" aria-modal="true">
      <div
        className="interactive-cherry-pick-modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          width: 720,
          maxWidth: '90vw',
          maxHeight: '85vh',
          display: 'flex',
          flexDirection: 'column',
          background: 'var(--bg-primary)',
          border: '1px solid var(--border)',
          borderRadius: 8,
          boxShadow: '0 12px 32px rgba(0, 0, 0, 0.6)',
          overflow: 'hidden',
          animation: 'slideUp 0.16s cubic-bezier(0.16, 1, 0.3, 1)',
        }}
      >
        {/* Header matching screenshot */}
        <div
          style={{
            padding: '16px 20px',
            background: 'var(--bg-secondary)',
            borderBottom: '1px solid var(--border)',
          }}
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              marginBottom: 8,
            }}
          >
            {/* Breadcrumb: repository > branch */}
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                fontSize: 'var(--font-size-xs)',
                color: 'var(--text-muted)',
              }}
            >
              <span>repository</span>
              <strong style={{ color: 'var(--text-primary)' }}>{repoName || 'current'}</strong>
              <span>&gt;</span>
              <span>branch</span>
              <strong style={{ color: 'var(--accent)' }}>{targetBranch}</strong>
            </div>

            <button
              className="toolbar-btn icon-only"
              onClick={onClose}
              title="Cancel (Esc)"
              style={{ border: 'none', background: 'transparent' }}
            >
              <Icon name="close" size={14} />
            </button>
          </div>

          <div style={{ display: 'flex', alignItems: 'baseline', gap: 12 }}>
            <h2
              style={{
                margin: 0,
                fontSize: 18,
                fontWeight: 700,
                color: '#e5a13a',
                letterSpacing: -0.2,
              }}
            >
              Interactive Cherry Pick
            </h2>
            <div style={{ fontSize: 'var(--font-size-sm)', color: 'var(--text-secondary)' }}>
              Cherry picking <strong>{activeCount}</strong> commit{activeCount !== 1 ? 's' : ''} onto{' '}
              <span
                className="mono"
                style={{
                  background: 'rgba(181, 126, 220, 0.25)',
                  color: '#d4a4f8',
                  padding: '2px 6px',
                  borderRadius: 3,
                  fontWeight: 600,
                  fontSize: 'var(--font-size-xs)',
                }}
              >
                {targetHash ? shortHash(targetHash) : targetBranch}
              </span>
            </div>
          </div>
        </div>

        {/* Error message banner */}
        {error && (
          <div
            style={{
              background: 'rgba(241, 76, 76, 0.15)',
              borderBottom: '1px solid var(--danger)',
              color: 'var(--danger)',
              padding: '10px 20px',
              fontSize: 'var(--font-size-sm)',
              display: 'flex',
              alignItems: 'center',
              gap: 8,
            }}
          >
            <Icon name="warning" size={14} />
            <span style={{ flex: 1 }}>{error}</span>
          </div>
        )}

        {/* Commit Items List */}
        <div style={{ flex: 1, overflowY: 'auto', padding: '16px 20px', display: 'flex', flexDirection: 'column', gap: 10 }}>
          {items.map((item, idx) => {
            const isDropped = item.action === 'drop';
            const isReword = item.action === 'reword';

            return (
              <div
                key={item.hash}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 8,
                  padding: '10px 14px',
                  borderRadius: 6,
                  background: isDropped ? 'rgba(255, 255, 255, 0.02)' : 'var(--bg-secondary)',
                  border: isDropped
                    ? '1px dashed rgba(255, 255, 255, 0.1)'
                    : isReword
                    ? '1px solid rgba(229, 161, 58, 0.4)'
                    : '1px solid var(--border)',
                  opacity: isDropped ? 0.6 : 1,
                  transition: 'all 0.15s ease',
                }}
              >
                {/* Main Row */}
                <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
                  {/* Action Selector */}
                  <ActionSelector
                    action={item.action}
                    onChange={(act) => setItemAction(idx, act)}
                  />

                  {/* Avatar / Lane bullet icon */}
                  <div
                    style={{
                      width: 24,
                      height: 24,
                      borderRadius: '50%',
                      background: 'linear-gradient(135deg, #b57edc, #4c9df3)',
                      color: '#ffffff',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      fontSize: 10,
                      fontWeight: 700,
                      flexShrink: 0,
                    }}
                    title={item.author}
                  >
                    {item.author.slice(0, 2).toUpperCase()}
                  </div>

                  {/* Commit Hash badge */}
                  <span
                    className="mono"
                    style={{
                      fontSize: 'var(--font-size-xs)',
                      color: 'var(--text-muted)',
                      flexShrink: 0,
                    }}
                  >
                    {shortHash(item.hash)}
                  </span>

                  {/* Subject preview (if not reword) */}
                  {!isReword && (
                    <span
                      style={{
                        flex: 1,
                        fontSize: 'var(--font-size-sm)',
                        fontWeight: 500,
                        color: isDropped ? 'var(--text-muted)' : 'var(--text-primary)',
                        textDecoration: isDropped ? 'line-through' : undefined,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {item.originalSubject}
                    </span>
                  )}

                  {isReword && (
                    <span
                      style={{
                        fontSize: 'var(--font-size-xs)',
                        color: '#e5a13a',
                        fontWeight: 600,
                        textTransform: 'uppercase',
                        letterSpacing: 0.5,
                      }}
                    >
                      Edit commit message:
                    </span>
                  )}

                  {/* Move Up / Down reordering buttons */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 2, marginLeft: 'auto' }}>
                    <button
                      type="button"
                      className="toolbar-btn icon-only"
                      disabled={idx === 0}
                      onClick={() => moveItem(idx, 'up')}
                      title="Move earlier in application order"
                      style={{ padding: '2px 4px' }}
                    >
                      <Icon name="arrow-up" size={12} />
                    </button>
                    <button
                      type="button"
                      className="toolbar-btn icon-only"
                      disabled={idx === items.length - 1}
                      onClick={() => moveItem(idx, 'down')}
                      title="Move later in application order"
                      style={{ padding: '2px 4px' }}
                    >
                      <Icon name="arrow-down" size={12} />
                    </button>
                  </div>
                </div>

                {/* Inline message editor when Reword is chosen */}
                {isReword && (
                  <div style={{ paddingLeft: 36 }}>
                    <textarea
                      rows={2}
                      value={item.message}
                      onChange={(e) => setItemMessage(idx, e.target.value)}
                      placeholder="Enter new commit message..."
                      style={{
                        width: '100%',
                        padding: '6px 10px',
                        fontSize: 'var(--font-size-sm)',
                        borderRadius: 4,
                        border: '1px solid var(--border)',
                        background: 'var(--bg-primary)',
                        color: 'var(--text-primary)',
                        outline: 'none',
                        resize: 'vertical',
                      }}
                    />
                  </div>
                )}
              </div>
            );
          })}
        </div>

        {/* Footer controls */}
        <div
          style={{
            padding: '12px 20px',
            background: 'var(--bg-secondary)',
            borderTop: '1px solid var(--border)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <div style={{ fontSize: 'var(--font-size-sm)', color: 'var(--text-muted)' }}>
            Order: oldest at top, newest at bottom. Commits marked as Drop will be skipped.
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <button
              type="button"
              className="toolbar-btn"
              onClick={onClose}
              disabled={loading}
              style={{ padding: '6px 16px' }}
            >
              Cancel
            </button>

            <button
              type="button"
              className="toolbar-btn primary"
              onClick={handleExecute}
              disabled={loading || activeCount === 0}
              style={{
                padding: '6px 20px',
                fontWeight: 600,
                gap: 6,
                background: '#e5a13a',
                color: '#1e1e1e',
              }}
            >
              <Icon name={loading ? 'loading' : 'repo-clone'} spin={loading} size={13} />
              <span>
                {loading ? 'Cherry-picking…' : `Cherry Pick (${activeCount})`}
              </span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
