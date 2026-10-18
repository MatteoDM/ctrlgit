import { useEffect, useState } from 'react';
import type { FileBlameResult } from '../../shared/protocol';
import { backend } from '../../tauri-bridge';
import { relativeTime, shortHash } from '../../utils/format';
import { Icon } from '../Shared/Icon';

interface BlameViewTabProps {
  path: string;
  revision?: string;
  onClose?: () => void;
  onOpenCommitDetail?: (hash: string) => void;
}

export function BlameViewTab({
  path,
  revision,
  onClose,
  onOpenCommitDetail,
}: BlameViewTabProps) {
  const [blame, setBlame] = useState<FileBlameResult | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);

  const loadBlame = async () => {
    try {
      setLoading(true);
      setError(null);
      const res = await backend.getFileBlame(path, revision);
      setBlame(res);
    } catch (err) {
      console.error('Failed to load blame:', err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadBlame();
  }, [path, revision]);

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        background: 'var(--bg-primary)',
        overflow: 'hidden',
      }}
    >
      {/* Blame Toolbar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '8px 16px',
          background: 'var(--bg-secondary)',
          borderBottom: '1px solid var(--border)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <Icon name="history" size={16} />
          <span style={{ fontWeight: 600, fontSize: 'var(--font-size-base)' }}>
            Blame: <span className="mono">{path}</span>
          </span>
          {revision && (
            <span className="mono muted" style={{ fontSize: 'var(--font-size-xs)' }}>
              @{revision.slice(0, 8)}
            </span>
          )}
          {blame && (
            <span className="count-badge" title="Total lines">
              {blame.lines.length} lines
            </span>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <button className="toolbar-btn icon-only" onClick={loadBlame} title="Reload blame">
            <Icon name="refresh" size={14} spin={loading} />
          </button>
          {onClose && (
            <button className="toolbar-btn icon-only" onClick={onClose} title="Close blame tab">
              <Icon name="close" size={14} />
            </button>
          )}
        </div>
      </div>

      {/* Content Area */}
      {loading && (
        <div className="empty" style={{ flex: 1 }}>
          <Icon name="loading" spin size={28} />
          <div>Computing git blame...</div>
        </div>
      )}

      {error && (
        <div style={{ padding: 20, color: 'var(--danger)' }}>
          <Icon name="warning" size={16} /> {error}
        </div>
      )}

      {!loading && blame && (
        <div
          style={{
            flex: 1,
            overflow: 'auto',
            fontFamily: 'var(--font-mono)',
            fontSize: 'var(--font-size-sm)',
            lineHeight: '20px',
            background: 'var(--bg-primary)',
          }}
        >
          <table
            style={{
              width: '100%',
              borderCollapse: 'collapse',
              tableLayout: 'fixed',
            }}
          >
            <colgroup>
              <col style={{ width: 85 }} />
              <col style={{ width: 140 }} />
              <col style={{ width: 100 }} />
              <col style={{ width: 50 }} />
              <col />
            </colgroup>
            <tbody>
              {blame.lines.map((line, idx) => {
                const codeLine = blame.content[idx] ?? '';
                const isCommitted = line.committed && line.hash && !line.hash.startsWith('0000000');
                const isFirstOfBlock = idx === 0 || blame.lines[idx - 1]?.hash !== line.hash;

                return (
                  <tr
                    key={idx}
                    style={{
                      borderTop: isFirstOfBlock && idx > 0 ? '1px solid var(--border-subtle)' : undefined,
                    }}
                  >
                    {/* Commit SHA */}
                    <td
                      style={{
                        padding: '0 8px',
                        color: 'var(--accent)',
                        cursor: isCommitted ? 'pointer' : 'default',
                        userSelect: 'none',
                        verticalAlign: 'top',
                      }}
                      onClick={() => {
                        if (isCommitted && onOpenCommitDetail) {
                          onOpenCommitDetail(line.hash);
                        }
                      }}
                      title={line.summary ? `${line.summary} (${line.hash})` : line.hash}
                    >
                      {isFirstOfBlock ? (isCommitted ? shortHash(line.hash) : 'Uncommitted') : ''}
                    </td>

                    {/* Author */}
                    <td
                      style={{
                        padding: '0 8px',
                        color: 'var(--text-secondary)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        userSelect: 'none',
                        verticalAlign: 'top',
                      }}
                      title={line.author}
                    >
                      {isFirstOfBlock ? line.author : ''}
                    </td>

                    {/* Date */}
                    <td
                      style={{
                        padding: '0 8px',
                        color: 'var(--text-muted)',
                        fontSize: 'var(--font-size-xs)',
                        userSelect: 'none',
                        verticalAlign: 'top',
                      }}
                    >
                      {isFirstOfBlock && line.date > 0 ? relativeTime(line.date) : ''}
                    </td>

                    {/* Line number */}
                    <td
                      style={{
                        padding: '0 8px',
                        textAlign: 'right',
                        color: 'var(--text-muted)',
                        userSelect: 'none',
                        borderRight: '1px solid var(--border)',
                        verticalAlign: 'top',
                      }}
                    >
                      {idx + 1}
                    </td>

                    {/* Code content */}
                    <td
                      style={{
                        padding: '0 12px',
                        whiteSpace: 'pre',
                        color: 'var(--text-primary)',
                      }}
                    >
                      {codeLine}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
