import {Link} from 'react-router';
import {AlertTriangle, Apple, CheckCircle2, Send, Ticket} from 'lucide-react';
import {PageHeader} from '@/components/PageHeader';
import {MetricCard} from '@/components/MetricCard';
import {ChartCard, DeliveryChart} from '@/components/charts';
import {DataTable} from '@/components/DataTable';
import {EmptyState} from '@/components/EmptyState';
import {ErrorNotice} from '@/components/ErrorNotice';
import {Dot, Pill} from '@/components/Pill';
import {RelativeTime} from '@/components/RelativeTime';
import {Button} from '@/components/ui/button';
import {Skeleton} from '@/components/ui/skeleton';
import {useApi} from '@/lib/useApi';
import {formatNumber, formatPercent} from '@/lib/utils';
import type {Overview} from '@/lib/types';

function AppleStatus({apns}: {apns: Overview['apns']}) {
	const {configured, status} = apns;
	if (!configured) return <MetricCard label="Apple connection" value="No key" tone="red" icon={AlertTriangle} hint="Set HATO_APNS_KEY_FILE on the server." />;
	const failing = status.lastErrorAt != null && (status.lastOkAt == null || status.lastErrorAt > status.lastOkAt);
	return (
		<MetricCard
			label="Apple connection"
			icon={Apple}
			tone={failing ? 'red' : 'green'}
			value={<Dot tone={failing ? 'red' : status.lastOkAt ? 'green' : 'muted'}><span className="text-base">{failing ? 'Failing' : status.lastOkAt ? 'Working' : 'Not used yet'}</span></Dot>}
			hint={failing ? status.lastError : <>Key {configured.keyId} · last push <RelativeTime unix={status.lastOkAt} /></>}
		/>
	);
}

export function OverviewPage() {
	const {data, error, loading} = useApi<Overview>('/api/overview');
	if (error) return <ErrorNotice error={error} />;

	const totals = data?.totals;
	const attempted = totals ? totals.sent + totals.failed + totals.unregistered : 0;
	// Unregistered devices are normal churn; only real failures above 5% count as a problem.
	const failing = !!totals && totals.failed / Math.max(attempted, 1) > 0.05;
	return (
		<>
			<PageHeader title="Overview" description="Pushes relayed to Apple in the last 30 days. Hato never sees what they say." />
			<div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
				{!data ? Array.from({length: 4}, (_, i) => <Skeleton key={i} className="h-[98px] rounded-lg" />) : (
					<>
						<MetricCard label="Pushes sent" value={formatNumber(totals!.sent)} icon={Send} tone="green" hint={`${formatNumber(totals!.rateLimited)} rate-limited`} />
						<MetricCard
							label="Failure rate"
							value={formatPercent(totals!.failed + totals!.unregistered, attempted)}
							icon={failing ? AlertTriangle : CheckCircle2}
							tone={failing ? 'red' : 'green'}
							hint={`${formatNumber(totals!.failed)} failed · ${formatNumber(totals!.unregistered)} unregistered`}
						/>
						<MetricCard label="Active tickets" value={formatNumber(data.activeTickets)} icon={Ticket} tone="blue" hint="Devices that can receive pushes" />
						<AppleStatus apns={data.apns} />
					</>
				)}
			</div>

			<div className="mt-4">
				<ChartCard title="Pushes per day">
					{data ? <DeliveryChart days={data.days} /> : <Skeleton className="h-60" />}
				</ChartCard>
			</div>

			<section className="mt-6">
				<div className="mb-3 flex items-center justify-between">
					<h2 className="text-sm font-medium">Apps</h2>
					<Button asChild variant="ghost" size="sm"><Link to="/apps">Manage apps</Link></Button>
				</div>
				<DataTable
					loading={loading}
					rows={data?.apps}
					rowKey={(a) => String(a.id)}
					empty={<EmptyState title="No apps yet" description="Register the bundle ID of an iOS app so its devices can get tickets." action={<Button asChild size="sm"><Link to="/apps?new=1">Register app</Link></Button>} />}
					columns={[
						{header: 'App', cell: (a) => <div className="min-w-0"><div className="font-medium text-foreground">{a.name}</div><div className="font-mono text-xs text-muted-foreground">{a.bundleId}</div></div>},
						{header: 'Status', cell: (a) => a.enabled ? <Pill tone="green">Enabled</Pill> : <Pill tone="muted">Disabled</Pill>},
						{header: 'Sent', className: 'text-right tabular-nums', cell: (a) => formatNumber(a.sent)},
						{header: 'Failure rate', className: 'text-right tabular-nums', cell: (a) => formatPercent(a.failed, a.sent + a.failed)},
						{header: 'Active tickets', className: 'text-right tabular-nums', cell: (a) => formatNumber(a.activeTickets)},
					]}
				/>
			</section>
		</>
	);
}
