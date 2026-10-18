import { Fragment, type ReactNode } from 'react';
import type { Filter, RepoState, Scope } from '../../shared/protocol';
import { scopeRefName } from '../../shared/scope';
import { backend } from '../../tauri-bridge';
import { Icon } from '../Shared/Icon';

const NAMED = 3;

function describeFilter(filter: Filter): ReactNode {
  if (filter.kind === 'path') {
    return (
      <>
        History of <b>{filter.path}</b>
        {filter.renamedFrom?.length ? (
          <span className="muted"> · earlier {filter.renamedFrom.join(', ')}</span>
        ) : null}
      </>
    );
  }
  if (filter.kind === 'ref') {
    return (
      <>
        Only the history of <b>{scopeRefName(filter.ref)}</b>
      </>
    );
  }
  const what = {
    message: 'Commits matching message',
    author: 'Commits by author',
    pickaxe: 'Commits adding/removing',
    regex: 'Commits matching regex',
  }[filter.kind];
  return (
    <>
      {what} <b>&quot;{filter.query}&quot;</b>
    </>
  );
}

function describeScope(scope: Scope): ReactNode {
  if (scope.kind === 'current') return <b>current branch</b>;
  if (scope.kind === 'local') return <b>local branches</b>;
  const names = scope.refs.map(scopeRefName);
  return (
    <>
      {names.slice(0, NAMED).map((name, index) => (
        <Fragment key={name}>
          {index > 0 && ', '}
          <b>{name}</b>
        </Fragment>
      ))}
      {names.length > NAMED && ` and ${names.length - NAMED} more`}
    </>
  );
}

interface FilterBarProps {
  state: RepoState;
}

export function FilterBar({ state }: FilterBarProps) {
  const { filter, scope } = state;
  if (!filter && !scope) return null;

  const count = state.rows.length;

  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        padding: '6px 14px',
        background: 'var(--bg-tertiary)',
        borderBottom: '1px solid var(--border)',
        fontSize: 'var(--font-size-sm)',
        gap: 10,
      }}
    >
      <Icon name={filter ? 'filter' : 'list-filter'} size={14} />

      <div style={{ flex: 1, display: 'flex', alignItems: 'center', gap: 6 }}>
        {filter ? describeFilter(filter) : <>Solo mode: history of {scope ? describeScope(scope) : null}</>}
        {filter && scope && <span className="muted"> · in {describeScope(scope)}</span>}
        <span className="muted">
          · {count}
          {state.hasMore ? '+' : ''} {count === 1 ? 'commit' : 'commits'}
        </span>
      </div>

      {filter ? (
        <button
          className="toolbar-btn"
          onClick={() => backend.setFilter(null)}
          style={{ height: 24, fontSize: 'var(--font-size-xs)' }}
        >
          <Icon name="close" size={11} />
          <span>Show all commits</span>
        </button>
      ) : (
        <button
          className="toolbar-btn"
          onClick={() => backend.setScope(null)}
          style={{ height: 24, fontSize: 'var(--font-size-xs)' }}
        >
          <Icon name="close" size={11} />
          <span>Show all branches (Exit Solo)</span>
        </button>
      )}
    </div>
  );
}
