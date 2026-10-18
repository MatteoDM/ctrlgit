import { memo } from 'react';
import type { GraphRow } from '../../shared/protocol';
import { getLaneColor } from '../../utils/format';

interface GraphCellProps {
  graph: GraphRow;
  width: number;
  height: number;
  lane: number;
  hollow?: boolean;
}

export const GraphCell = memo(function GraphCell({
  graph,
  width,
  height,
  lane,
  hollow = false,
}: GraphCellProps) {
  const mid = height / 2;
  const laneX = (index: number) => lane / 2 + 3 + index * lane;
  const x = laneX(graph.col);
  const radius = lane < 11 ? 3 : 4;

  return (
    <svg
      className="graph-svg"
      width={width}
      height={height}
      style={{ display: 'block', overflow: 'visible' }}
      aria-hidden="true"
    >
      {graph.top.map((line, index) => {
        const from = laneX(line.from);
        const to = laneX(line.to);
        const d =
          from === to
            ? `M${from} 0V${mid}`
            : `M${from} 0C${from} ${mid} ${to} 0 ${to} ${mid}`;
        return (
          <path
            key={`t${index}`}
            d={d}
            stroke={getLaneColor(line.color)}
            strokeWidth="2"
            fill="none"
          />
        );
      })}
      {graph.bottom.map((line, index) => {
        const from = laneX(line.from);
        const to = laneX(line.to);
        const d =
          from === to
            ? `M${from} ${mid}V${height}`
            : `M${from} ${mid}C${from} ${height} ${to} ${mid} ${to} ${height}`;
        return (
          <path
            key={`b${index}`}
            d={d}
            stroke={getLaneColor(line.color)}
            strokeWidth="2"
            strokeDasharray={hollow ? '3 3' : undefined}
            fill="none"
          />
        );
      })}
      {hollow ? (
        <circle
          cx={x}
          cy={mid}
          r={radius}
          stroke={getLaneColor(graph.color)}
          strokeWidth="2"
          fill="var(--bg-primary)"
        />
      ) : (
        <circle
          cx={x}
          cy={mid}
          r={radius}
          fill={getLaneColor(graph.color)}
        />
      )}
    </svg>
  );
});
