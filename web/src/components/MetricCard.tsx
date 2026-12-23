import type {LucideIcon} from 'lucide-react';
import {toneColor, type Tone} from './Pill';

export function MetricCard({label, value, hint, icon: Icon, tone = 'blue'}: {label: string; value: React.ReactNode; hint?: React.ReactNode; icon?: LucideIcon; tone?: Tone}) {
	return (
		<div className="rounded-lg border bg-card p-4">
			<div className="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
				<span>{label}</span>
				{Icon && <Icon aria-hidden className="size-4" style={{color: toneColor[tone]}} />}
			</div>
			<div className="mt-2 text-2xl font-semibold tabular-nums text-foreground">{value}</div>
			{hint && <div className="mt-1 truncate text-xs text-muted-foreground">{hint}</div>}
		</div>
	);
}
