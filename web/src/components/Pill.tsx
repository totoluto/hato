import {Ban, CheckCircle2, CircleOff, Clock, Gauge, TimerOff, XCircle, type LucideIcon} from 'lucide-react';
import {cn} from '@/lib/utils';

export type Tone = 'green' | 'blue' | 'yellow' | 'red' | 'orange' | 'magenta' | 'muted';

export const toneClass: Record<Tone, string> = {
	green: 'text-tn-green bg-tn-green/10 border-tn-green/30',
	blue: 'text-tn-blue bg-tn-blue/10 border-tn-blue/30',
	yellow: 'text-tn-yellow bg-tn-yellow/10 border-tn-yellow/30',
	red: 'text-tn-red bg-tn-red/10 border-tn-red/30',
	orange: 'text-tn-orange bg-tn-orange/10 border-tn-orange/30',
	magenta: 'text-tn-magenta bg-tn-magenta/10 border-tn-magenta/30',
	muted: 'text-dim bg-raised border-border-strong',
};

export const toneColor: Record<Tone, string> = {
	green: 'var(--tn-green)', blue: 'var(--tn-blue)', yellow: 'var(--tn-yellow)', red: 'var(--tn-red)',
	orange: 'var(--tn-orange)', magenta: 'var(--tn-magenta)', muted: 'var(--tn-muted)',
};

export function Pill({tone, children, className}: {tone: Tone; children: React.ReactNode; className?: string}) {
	return <span className={cn('inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs font-medium whitespace-nowrap', toneClass[tone], className)}>{children}</span>;
}

/** Results and statuses with colour, icon and text, so the meaning never depends on colour alone. */
const STATUS: Record<string, [Tone, LucideIcon, string]> = {
	sent: ['green', CheckCircle2, 'Sent'],
	rejected: ['red', Ban, 'Rejected'],
	failed: ['red', XCircle, 'Failed'],
	unregistered: ['orange', CircleOff, 'Unregistered'],
	rateLimited: ['yellow', Gauge, 'Rate-limited'],
	active: ['green', CheckCircle2, 'Active'],
	expired: ['muted', TimerOff, 'Expired'],
	revoked: ['red', Ban, 'Revoked'],
	pending: ['yellow', Clock, 'Pending'],
};

export const statusTone = (status: string): Tone => STATUS[status]?.[0] ?? 'muted';
export const statusLabel = (status: string) => STATUS[status]?.[2] ?? status;

export function StatusBadge({status}: {status: string}) {
	const [tone, Icon, text] = STATUS[status] ?? ['muted', Clock, status];
	return (
		<Pill tone={tone}>
			<Icon aria-hidden className="size-3" />
			{text}
		</Pill>
	);
}

export function Dot({tone, children}: {tone: Tone; children: React.ReactNode}) {
	return (
		<span className="inline-flex items-center gap-1.5 text-xs">
			<span aria-hidden className="size-2 rounded-full" style={{background: toneColor[tone], boxShadow: tone === 'green' ? '0 0 6px var(--tn-green)' : undefined}} />
			<span style={{color: toneColor[tone]}}>{children}</span>
		</span>
	);
}
