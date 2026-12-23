import {lazy, Suspense} from 'react';
import {Skeleton} from '@/components/ui/skeleton';
import type {DayStat} from '@/lib/types';

const Chart = lazy(() => import('./DeliveryChart'));

export const SERIES = [
	{key: 'sent', label: 'Sent', color: 'var(--tn-green)'},
	{key: 'failed', label: 'Failed', color: 'var(--tn-red)'},
	{key: 'unregistered', label: 'Unregistered', color: 'var(--tn-orange)'},
	{key: 'rateLimited', label: 'Rate-limited', color: 'var(--tn-yellow)'},
] as const;

export const dayLabel = (day: string) => new Date(day + 'T00:00:00Z').toLocaleDateString('en-GB', {day: 'numeric', month: 'short', timeZone: 'UTC'});

export function ChartCard({title, children}: {title: string; children: React.ReactNode}) {
	return (
		<section className="rounded-lg border bg-card p-4">
			<div className="mb-3 flex flex-wrap items-center justify-between gap-2">
				<h2 className="text-sm font-medium text-foreground">{title}</h2>
				<ul className="flex flex-wrap gap-3 text-xs text-muted-foreground">
					{SERIES.map((s) => <li key={s.key} className="flex items-center gap-1.5"><span aria-hidden className="size-2 rounded-sm" style={{background: s.color}} />{s.label}</li>)}
				</ul>
			</div>
			{children}
		</section>
	);
}

export function DeliveryChart({days, height = 240}: {days: DayStat[]; height?: number}) {
	if (!days.some((d) => d.sent + d.failed + d.unregistered + d.rateLimited)) {
		return <p className="grid place-items-center text-sm text-muted-foreground" style={{height}}>No pushes in the last 30 days yet.</p>;
	}
	return <Suspense fallback={<Skeleton style={{height}} />}><Chart days={days} height={height} /></Suspense>;
}
