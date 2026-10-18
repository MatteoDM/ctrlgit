import { useEffect, useState } from 'react';
import type { DiffSource, FileChange } from '../../shared/protocol';
import { backend, emitUiEvent } from '../../tauri-bridge';
import { Icon } from '../Shared/Icon';

interface DiffViewerProps {
  diffText: string;
  file?: FileChange;
  source?: DiffSource;
  onClose?: () => void;
  onStage?: () => void;
  onUnstage?: () => void;
  onDiscard?: () => void;
}

interface ParsedHunk {
  header: string;
  oldStart: number;
  newStart: number;
  lines: Array<{
    type: 'add' | 'del' | 'context';
    text: string;
    oldLine?: number;
    newLine?: number;
  }>;
}

function parseUnifiedDiff(rawDiff: string): ParsedHunk[] {
  const hunks: ParsedHunk[] = [];
  let currentHunk: ParsedHunk | null = null;
  let oldLine = 0;
  let newLine = 0;

  for (const line of rawDiff.split('\n')) {
    if (line.startsWith('@@')) {
      const match = line.match(/@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/);
      if (match) {
        oldLine = parseInt(match[1], 10);
        newLine = parseInt(match[2], 10);
      }
      currentHunk = {
        header: line,
        oldStart: oldLine,
        newStart: newLine,
        lines: [],
      };
      hunks.push(currentHunk);
    } else if (currentHunk) {
      if (line.startsWith('+')) {
        currentHunk.lines.push({
          type: 'add',
          text: line.slice(1),
          newLine: newLine++,
        });
      } else if (line.startsWith('-')) {
        currentHunk.lines.push({
          type: 'del',
          text: line.slice(1),
          oldLine: oldLine++,
        });
      } else if (line.startsWith(' ')) {
        currentHunk.lines.push({
          type: 'context',
          text: line.slice(1),
          oldLine: oldLine++,
          newLine: newLine++,
        });
      }
    }
  }

  return hunks;
}

export function DiffViewer({
  diffText,
  file,
  source,
  onClose,
  onStage,
  onUnstage,
  onDiscard,
}: DiffViewerProps) {
  const [mode, setMode] = useState<'unified' | 'split'>(() => {
    const saved = localStorage.getItem('gitardo:diffStyle');
    if (saved === 'split' || saved === 'unified') return saved;
    return 'unified';
  });

  useEffect(() => {
    backend.getAppConfig().then((cfg) => {
      const cfgStyle = cfg?.['gitardo.diff.style'];
      if (cfgStyle === 'split' || cfgStyle === 'unified') {
        const local = localStorage.getItem('gitardo:diffStyle');
        if (!local) {
          setMode(cfgStyle);
        }
      }
    }).catch(() => {});
  }, []);

  const handleModeChange = (newMode: 'unified' | 'split') => {
    setMode(newMode);
    localStorage.setItem('gitardo:diffStyle', newMode);
    backend.setAppConfigKey('diff.style', newMode).catch(() => {});
  };

  const hunks = parseUnifiedDiff(diffText);

  // Close on Escape key
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && onClose) {
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [onClose]);

  let additions = 0;
  let deletions = 0;
  for (const h of hunks) {
    for (const l of h.lines) {
      if (l.type === 'add') additions++;
      if (l.type === 'del') deletions++;
    }
  }

  return (
    <div className="diff-viewer-container">
      {/* Diff Toolbar */}
      <div className="diff-toolbar">
        <div className="diff-toolbar-left">
          {onClose && (
            <button
              className="toolbar-btn"
              onClick={onClose}
              title="Return to Commit Graph (Esc)"
              style={{ fontWeight: 600, gap: 6, marginRight: 8 }}
            >
              <Icon name="arrow-left" size={13} />
              <span>Back to Graph</span>
            </button>
          )}

          {file && (
            <>
              <span
                className={`status-pill status-${file.status}`}
                title={`Status: ${file.status}`}
              >
                {file.status}
              </span>
              <span className="diff-filename mono">{file.path}</span>
              {file.oldPath && (
                <span className="muted mono"> (renamed from {file.oldPath})</span>
              )}
              {source && (
                <span className="muted" style={{ fontSize: 'var(--font-size-xs)', textTransform: 'capitalize' }}>
                  ({typeof source === 'string' ? source : 'commit'})
                </span>
              )}
            </>
          )}

          <div className="diff-stats">
            {additions > 0 && <span className="stat-add">+{additions}</span>}
            {deletions > 0 && <span className="stat-del">-{deletions}</span>}
          </div>
        </div>

        <div className="diff-toolbar-right">
          <div className="button-group diff-style-toggle" role="radiogroup" aria-label="Diff View Mode">
            <button
              className={`toolbar-btn ${mode === 'unified' ? 'active' : ''}`}
              onClick={() => handleModeChange('unified')}
              title="Unified view (single column)"
              aria-checked={mode === 'unified'}
              role="radio"
              style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}
            >
              <Icon name="diff-unified" size={13} />
              <span>Unified</span>
            </button>
            <button
              className={`toolbar-btn ${mode === 'split' ? 'active' : ''}`}
              onClick={() => handleModeChange('split')}
              title="Side-by-side view (split columns)"
              aria-checked={mode === 'split'}
              role="radio"
              style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}
            >
              <Icon name="diff-split" size={13} />
              <span>Side-by-Side</span>
            </button>
          </div>

          {file && file.status !== 'D' && (
            <button
              className="toolbar-btn"
              title="View Blame for this file"
              onClick={() => {
                let rev: string | undefined = undefined;
                if (source && typeof source === 'object' && source.kind === 'commit') {
                  rev = source.hash;
                }
                emitUiEvent({ type: 'openBlame', path: file.path, revision: rev });
              }}
            >
              <Icon name="history" size={13} />
              <span>Blame</span>
            </button>
          )}

          {onStage && (
            <button className="toolbar-btn primary" onClick={onStage} title="Stage file">
              <Icon name="add" size={12} />
              <span>Stage</span>
            </button>
          )}

          {onUnstage && (
            <button className="toolbar-btn" onClick={onUnstage} title="Unstage file">
              <Icon name="dash" size={12} />
              <span>Unstage</span>
            </button>
          )}

          {onDiscard && (
            <button className="toolbar-btn danger" onClick={onDiscard} title="Discard changes">
              <Icon name="close" size={12} />
              <span>Discard</span>
            </button>
          )}

          {onClose && (
            <button className="toolbar-btn icon-only" onClick={onClose} title="Close diff">
              <Icon name="close" size={14} />
            </button>
          )}
        </div>
      </div>

      {/* Diff Content Scroller */}
      <div className="diff-content">
        {hunks.length === 0 ? (
          <div className="empty" style={{ padding: 40 }}>
            {diffText.trim() ? (
              <pre style={{ margin: 0, whiteSpace: 'pre-wrap' }}>{diffText}</pre>
            ) : (
              <div>No visible text differences.</div>
            )}
          </div>
        ) : mode === 'unified' ? (
          <div className="diff-unified-view mono">
            {hunks.map((hunk, hIdx) => (
              <div key={hIdx} className="diff-hunk">
                <div className="diff-hunk-header">{hunk.header}</div>
                {hunk.lines.map((line, lIdx) => (
                  <div
                    key={lIdx}
                    className={`diff-line line-${line.type}`}
                  >
                    <div className="line-num line-num-old">
                      {line.oldLine ?? ''}
                    </div>
                    <div className="line-num line-num-new">
                      {line.newLine ?? ''}
                    </div>
                    <div className="line-marker">
                      {line.type === 'add' ? '+' : line.type === 'del' ? '-' : ' '}
                    </div>
                    <div className="line-text">{line.text || ' '}</div>
                  </div>
                ))}
              </div>
            ))}
          </div>
        ) : (
          /* Side-by-Side (Split) View */
          <div className="diff-split-view mono">
            {hunks.map((hunk, hIdx) => {
              // Group consecutive changes into aligned rows
              const rows: Array<{
                left?: { num: number; text: string; type: 'del' | 'context' };
                right?: { num: number; text: string; type: 'add' | 'context' };
              }> = [];

              let i = 0;
              while (i < hunk.lines.length) {
                const line = hunk.lines[i];
                if (line.type === 'context') {
                  rows.push({
                    left: { num: line.oldLine!, text: line.text, type: 'context' },
                    right: { num: line.newLine!, text: line.text, type: 'context' },
                  });
                  i++;
                } else if (line.type === 'del') {
                  const delLine = line;
                  // Look ahead for paired addition
                  const next = hunk.lines[i + 1];
                  if (next && next.type === 'add') {
                    rows.push({
                      left: { num: delLine.oldLine!, text: delLine.text, type: 'del' },
                      right: { num: next.newLine!, text: next.text, type: 'add' },
                    });
                    i += 2;
                  } else {
                    rows.push({
                      left: { num: delLine.oldLine!, text: delLine.text, type: 'del' },
                    });
                    i++;
                  }
                } else if (line.type === 'add') {
                  rows.push({
                    right: { num: line.newLine!, text: line.text, type: 'add' },
                  });
                  i++;
                }
              }

              return (
                <div key={hIdx} className="diff-hunk">
                  <div className="diff-hunk-header">{hunk.header}</div>
                  {rows.map((row, rIdx) => (
                    <div key={rIdx} className="diff-split-row">
                      {/* Left side (Old) */}
                      <div className={`split-col left ${row.left ? `line-${row.left.type}` : 'empty-col'}`}>
                        <div className="line-num">{row.left?.num ?? ''}</div>
                        <div className="line-text">{row.left?.text ?? ''}</div>
                      </div>
                      {/* Right side (New) */}
                      <div className={`split-col right ${row.right ? `line-${row.right.type}` : 'empty-col'}`}>
                        <div className="line-num">{row.right?.num ?? ''}</div>
                        <div className="line-text">{row.right?.text ?? ''}</div>
                      </div>
                    </div>
                  ))}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
