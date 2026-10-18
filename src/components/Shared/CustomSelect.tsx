import { useState, useRef, useEffect } from 'react';
import { Icon } from './Icon';

export interface SelectOption {
  value: string;
  label: string;
  icon?: string;
  badge?: string | number;
  group?: string;
}

interface CustomSelectProps {
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  icon?: string;
  placeholder?: string;
  style?: React.CSSProperties;
  triggerStyle?: React.CSSProperties;
  menuStyle?: React.CSSProperties;
  compact?: boolean;
  className?: string;
  disabled?: boolean;
  footerAction?: {
    label: string;
    icon?: string;
    onClick: () => void;
  };
}

export function CustomSelect({
  value,
  options,
  onChange,
  icon,
  placeholder = 'Select...',
  style,
  triggerStyle,
  menuStyle,
  compact,
  className,
  disabled,
  footerAction,
}: CustomSelectProps) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState('');
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  // Close on outside click
  useEffect(() => {
    if (!open) return;
    const handleClickOutside = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
      }
    };
    window.addEventListener('mousedown', handleClickOutside);
    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('mousedown', handleClickOutside);
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [open]);

  // Focus search input when opening
  useEffect(() => {
    if (open && options.length > 5) {
      setTimeout(() => inputRef.current?.focus(), 50);
    }
  }, [open, options.length]);

  const selectedOption = options.find((o) => o.value === value);

  const filteredOptions = filter
    ? options.filter((o) => o.label.toLowerCase().includes(filter.toLowerCase()))
    : options;

  // Group options if groups are present
  const groups: Record<string, SelectOption[]> = {};
  const ungrouped: SelectOption[] = [];

  for (const opt of filteredOptions) {
    if (opt.group) {
      if (!groups[opt.group]) groups[opt.group] = [];
      groups[opt.group].push(opt);
    } else {
      ungrouped.push(opt);
    }
  }

  return (
    <div
      ref={containerRef}
      className={`custom-select-container ${compact ? 'compact' : ''} ${className || ''}`}
      style={{
        position: 'relative',
        display: 'inline-block',
        ...style,
      }}
    >
      {/* Trigger Button */}
      <button
        type="button"
        className="custom-select-trigger"
        disabled={disabled}
        onClick={() => {
          if (disabled) return;
          setOpen((prev) => !prev);
          setFilter('');
        }}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: compact ? 4 : 6,
          padding: compact ? '2px 8px' : '4px 10px',
          height: compact ? 24 : undefined,
          background: 'var(--bg-secondary)',
          color: 'var(--text-primary)',
          border: '1px solid var(--border)',
          borderRadius: 4,
          fontSize: compact ? 'var(--font-size-xs)' : 'var(--font-size-sm)',
          cursor: disabled ? 'not-allowed' : 'pointer',
          maxWidth: compact ? 180 : 280,
          whiteSpace: 'nowrap',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          fontWeight: 500,
          opacity: disabled ? 0.6 : 1,
          ...triggerStyle,
        }}
      >
        {icon && <Icon name={icon} size={compact ? 11 : 13} style={{ color: 'var(--accent)', flexShrink: 0 }} />}
        <span
          style={{
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
            flex: 1,
            color: 'var(--text-primary)',
          }}
        >
          {selectedOption ? selectedOption.label : placeholder}
        </span>
        <Icon
          name={open ? 'chevron-up' : 'chevron-down'}
          size={compact ? 9 : 11}
          style={{ opacity: 0.7, flexShrink: 0 }}
        />
      </button>

      {/* Dropdown Menu */}
      {open && (
        <div
          className="custom-select-menu"
          style={{
            position: 'absolute',
            top: 'calc(100% + 4px)',
            left: 0,
            zIndex: 10000,
            minWidth: compact ? 130 : 220,
            maxWidth: 320,
            background: 'var(--bg-primary)',
            color: 'var(--text-primary)',
            border: '1px solid var(--border)',
            borderRadius: 4,
            boxShadow: '0 6px 18px rgba(0, 0, 0, 0.45)',
            overflow: 'hidden',
            display: 'flex',
            flexDirection: 'column',
            ...menuStyle,
          }}
        >
          {/* Filter Input if many options */}
          {options.length > 5 && (
            <div
              style={{
                padding: '6px 8px',
                borderBottom: '1px solid var(--border-subtle)',
                background: 'var(--bg-secondary)',
                display: 'flex',
                alignItems: 'center',
                gap: 6,
              }}
            >
              <Icon name="search" size={12} style={{ opacity: 0.6 }} />
              <input
                ref={inputRef}
                type="text"
                placeholder="Search..."
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
                style={{
                  width: '100%',
                  border: 'none',
                  outline: 'none',
                  background: 'transparent',
                  color: 'var(--text-primary)',
                  fontSize: 'var(--font-size-xs)',
                  padding: 0,
                }}
              />
            </div>
          )}

          {/* Options List */}
          <div
            style={{
              maxHeight: 240,
              overflowY: 'auto',
              padding: '4px 0',
            }}
          >
            {ungrouped.map((opt) => {
              const isSelected = opt.value === value;
              return (
                <div
                  key={opt.value}
                  className={`custom-select-item ${isSelected ? 'active' : ''}`}
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                  }}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 8,
                    padding: '6px 12px',
                    fontSize: 'var(--font-size-sm)',
                    cursor: 'pointer',
                    background: isSelected ? 'var(--bg-selected)' : undefined,
                    color: isSelected ? '#ffffff' : 'var(--text-primary)',
                  }}
                >
                  {opt.icon && <Icon name={opt.icon} size={12} />}
                  <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {opt.label}
                  </span>
                  {isSelected && <Icon name="check" size={12} />}
                  {opt.badge !== undefined && (
                    <span className="count-badge" style={{ fontSize: 10 }}>
                      {opt.badge}
                    </span>
                  )}
                </div>
              );
            })}

            {Object.entries(groups).map(([groupName, groupOptions]) => (
              <div key={groupName}>
                <div
                  style={{
                    padding: '6px 12px 2px 12px',
                    fontSize: '10px',
                    fontWeight: 700,
                    textTransform: 'uppercase',
                    color: 'var(--text-muted)',
                    letterSpacing: 0.5,
                  }}
                >
                  {groupName}
                </div>
                {groupOptions.map((opt) => {
                  const isSelected = opt.value === value;
                  return (
                    <div
                      key={opt.value}
                      className={`custom-select-item ${isSelected ? 'active' : ''}`}
                      onClick={() => {
                        onChange(opt.value);
                        setOpen(false);
                      }}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 8,
                        padding: '5px 12px 5px 20px',
                        fontSize: 'var(--font-size-sm)',
                        cursor: 'pointer',
                        background: isSelected ? 'var(--bg-selected)' : undefined,
                        color: isSelected ? '#ffffff' : 'var(--text-primary)',
                      }}
                    >
                      {opt.icon && <Icon name={opt.icon} size={12} />}
                      <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {opt.label}
                      </span>
                      {isSelected && <Icon name="check" size={12} />}
                    </div>
                  );
                })}
              </div>
            ))}

            {filteredOptions.length === 0 && (
              <div style={{ padding: '8px 12px', color: 'var(--text-muted)', fontSize: 'var(--font-size-xs)' }}>
                No options found
              </div>
            )}
          </div>

          {/* Footer Action (e.g. Open Folder...) */}
          {footerAction && (
            <div
              style={{
                borderTop: '1px solid var(--border-subtle)',
                padding: '4px',
                background: 'var(--bg-secondary)',
              }}
            >
              <button
                type="button"
                className="toolbar-btn text-only"
                onClick={() => {
                  setOpen(false);
                  footerAction.onClick();
                }}
                style={{
                  width: '100%',
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  padding: '5px 8px',
                  fontSize: 'var(--font-size-xs)',
                  color: 'var(--accent)',
                  fontWeight: 600,
                }}
              >
                {footerAction.icon && <Icon name={footerAction.icon} size={12} />}
                <span>{footerAction.label}</span>
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
