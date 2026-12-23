import {Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis} from 'recharts';
import type {DayStat} from '@/lib/types';
import {dayLabel, SERIES} from './charts';

const axis = {stroke: 'var(--tn-comment)', tick: {fill: 'var(--tn-muted)', fontSize: 11}, tickLine: false, axisLine: false} as const;
const tooltip = {
	contentStyle: {background: 'var(--tn-raised)', border: '1px solid var(--tn-border-strong)', borderRadius: 6, fontSize: 12, color: 'var(--tn-fg)'},
	labelStyle: {color: 'var(--tn-fg-dim)'},
	cursor: {fill: 'rgba(122,162,247,0.06)'},
};

/** Stacked bars per UTC day. Its own chunk: Recharts is most of the bundle. */
export default function DeliveryChart({days, height}: {days: DayStat[]; height: number}) {
	return (
		<ResponsiveContainer width="100%" height={height}>
			<BarChart data={days} margin={{top: 4, right: 8, bottom: 0, left: -16}}>
				<CartesianGrid stroke="var(--tn-border)" vertical={false} />
				<XAxis dataKey="day" tickFormatter={dayLabel} minTickGap={24} {...axis} />
				<YAxis allowDecimals={false} {...axis} />
				<Tooltip {...tooltip} labelFormatter={(v) => dayLabel(String(v))} />
				{SERIES.map((s, i) => <Bar key={s.key} dataKey={s.key} name={s.label} stackId="day" fill={s.color} radius={i === SERIES.length - 1 ? [2, 2, 0, 0] : 0} maxBarSize={18} isAnimationActive={false} />)}
			</BarChart>
		</ResponsiveContainer>
	);
}
