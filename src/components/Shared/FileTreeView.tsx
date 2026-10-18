import { useState, useMemo } from 'react';
import type { FileChange } from '../../shared/protocol';
import { fileTree, type TreeNode } from '../../shared/tree';
import { Icon } from './Icon';

interface FileTreeViewProps {
  files: FileChange[];
  selectedFilePath?: string | null;
  onSelectFile: (file: FileChange) => void;
  onContextMenu?: (e: React.MouseEvent, file: FileChange) => void;
  renderActions?: (file: FileChange) => React.ReactNode;
  renderPrefix?: (file: FileChange) => React.ReactNode;
  filterText?: string;
}

function countLeaves<T>(node: TreeNode<T>): number {
  if (node.item !== undefined) return 1;
  return node.children.reduce((acc, child) => acc + countLeaves(child), 0);
}

export function FileTreeView({
  files,
  selectedFilePath,
  onSelectFile,
  onContextMenu,
  renderActions,
  renderPrefix,
  filterText = '',
}: FileTreeViewProps) {
  const [foldedPaths, setFoldedPaths] = useState<Set<string>>(() => new Set());

  const filteredFiles = useMemo(() => {
    if (!filterText.trim()) return files;
    const query = filterText.toLowerCase();
    return files.filter((f) => f.path.toLowerCase().includes(query));
  }, [files, filterText]);

  const tree = useMemo(() => {
    return fileTree(filteredFiles, (f) => f.path);
  }, [filteredFiles]);

  const toggleFold = (dirPath: string) => {
    setFoldedPaths((prev) => {
      const next = new Set(prev);
      if (next.has(dirPath)) {
        next.delete(dirPath);
      } else {
        next.add(dirPath);
      }
      return next;
    });
  };

  const renderNodes = (nodes: TreeNode<FileChange>[], depth: number = 0) => {
    return nodes.map((node) => {
      if (node.item !== undefined) {
        const file = node.item;
        const isSelected = selectedFilePath === file.path;
        return (
          <div
            key={`file:${file.path}`}
            onClick={() => onSelectFile(file)}
            onContextMenu={(e) => onContextMenu?.(e, file)}
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '4px 12px 4px 0',
              paddingLeft: 14 + depth * 14,
              borderBottom: '1px solid var(--border-subtle)',
              fontSize: 'var(--font-size-sm)',
              cursor: 'pointer',
              background: isSelected ? 'var(--bg-selected)' : undefined,
              color: isSelected ? '#ffffff' : undefined,
            }}
            title={file.path}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, overflow: 'hidden', flex: 1 }}>
              {renderPrefix && renderPrefix(file)}
              <span
                className="mono"
                style={{
                  fontWeight: 700,
                  fontSize: '11px',
                  width: 14,
                  textAlign: 'center',
                  flexShrink: 0,
                  color:
                    file.status === 'A' || file.status === '?'
                      ? 'var(--success)'
                      : file.status === 'D'
                      ? 'var(--danger)'
                      : 'var(--warning)',
                }}
              >
                {file.status}
              </span>
              <span
                className="mono"
                style={{
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                  fontSize: 'var(--font-size-sm)',
                }}
              >
                {node.name}
              </span>
            </div>

            {renderActions && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
                {renderActions(file)}
              </div>
            )}
          </div>
        );
      }

      const isFolded = foldedPaths.has(node.path);
      const leafCount = countLeaves(node);

      return (
        <div key={`dir:${node.path}`}>
          <div
            onClick={() => toggleFold(node.path)}
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '4px 12px 4px 0',
              paddingLeft: 8 + depth * 14,
              cursor: 'pointer',
              fontSize: 'var(--font-size-xs)',
              color: 'var(--text-secondary)',
              userSelect: 'none',
              background: 'var(--bg-secondary)',
              borderBottom: '1px solid var(--border-subtle)',
            }}
            title={node.path}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, overflow: 'hidden' }}>
              <Icon name={isFolded ? 'chevron-right' : 'chevron-down'} size={11} style={{ opacity: 0.7 }} />
              <Icon name="folder" size={13} style={{ color: 'var(--accent)', flexShrink: 0 }} />
              <span
                style={{
                  fontWeight: 600,
                  color: 'var(--text-primary)',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {node.name}
              </span>
            </div>
            <span className="count-badge" style={{ fontSize: 9, padding: '0 4px', opacity: 0.8 }}>
              {leafCount}
            </span>
          </div>

          {!isFolded && renderNodes(node.children, depth + 1)}
        </div>
      );
    });
  };

  if (filteredFiles.length === 0) {
    return (
      <div className="empty" style={{ padding: 20, fontSize: 'var(--font-size-xs)' }}>
        No matching files.
      </div>
    );
  }

  return <div className="file-tree-container">{renderNodes(tree, 0)}</div>;
}
