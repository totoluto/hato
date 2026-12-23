import {useState} from 'react';
import {Search, Send} from 'lucide-react';
import {PageHeader} from '@/components/PageHeader';
import {DataTable} from '@/components/DataTable';
import {EmptyState} from '@/components/EmptyState';
import {ErrorNotice} from '@/components/ErrorNotice';
import {AppFilter} from '@/components/AppFilter';
import {StatusBadge, statusTone, toneColor} from '@/components/Pill';
import {RelativeTime} from '@/components/RelativeTime';
import {Button} from '@/components/ui/button';
import {Input} from '@/components/ui/input';
import {Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle} from '@/components/ui/sheet';
import {qs} from '@/lib/api';
import {usePaged} from '@/lib/usePaged';
import {cn, formatBytes, formatDateTime, formatNumber, shortId} from '@/lib/utils';
import type {Deliveries, Delivery} from '@/lib/types';

/** Result tiles double as the filter; rate-limited pushes have no rows, only counts. "Failed" includes pushes Apple rejected. */
const TILES = [
	{key: '', label: 'All', count: (c: Deliveries['counts']) => c.sent + c.failed + c.unregistered},
	{key: 'sent', label: 'Sent', count: (c: Deliveries['counts']) => c.sent},
	{key: 'failed', label: 'Failed', count: (c: Deliveries['counts']) => c.failed},
	{key: 'unregistered', label: 'Unregistered', count: (c: Deliveries['counts']) => c.unregistered},
] as const;

const rowsOf = (page: Deliveries) => page.items;
const cursorOf = (row: Delivery) => row.id;

function Detail({delivery, onClose}: {delivery?: Delivery; onClose: () => void}) {
	const rows: [string, React.ReactNode][] = delivery ? [
		['Result', <StatusBadge status={delivery.result} />],
		['Apple\'s reason', delivery.reason ?? '—'],
		['Time', formatDateTime(delivery.createdAt)],
		['App', delivery.appName],
		['Ticket', <span className="font-mono text-xs break-all">{delivery.ticketId}</span>],
		['Payload size', formatBytes(delivery.payloadSize)],
		['Latency to Apple', delivery.latencyMs == null ? '—' : `${delivery.latencyMs} ms`],
	] : [];
	return (
		<Sheet open={!!delivery} onOpenChange={(open) => !open && onClose()}>
			<SheetContent className="w-full sm:max-w-md">
				<SheetHeader>
					<SheetTitle>Delivery #{delivery?.id}</SheetTitle>
					<SheetDescription>The content is end-to-end encrypted; Hato only knows its size.</SheetDescription>
				</SheetHeader>
				<dl className="grid gap-3 px-4 text-sm">
					{rows.map(([label, value]) => (
						<div key={label} className="grid grid-cols-[9rem_1fr] gap-2 border-b pb-3 last:border-0">
							<dt className="text-muted-foreground">{label}</dt>
							<dd className="min-w-0 text-foreground">{value}</dd>
						</div>
					))}
				</dl>
			</SheetContent>
		</Sheet>
	);
}

export function DeliveriesPage() {
	const [app, setApp] = useState('');
	const [result, setResult] = useState('');
	const [ticket, setTicket] = useState('');
	const [selected, setSelected] = useState<Delivery>();
	const list = usePaged<Delivery, Deliveries>(`/api/deliveries${qs({app, result, ticket: ticket.trim()})}`, rowsOf, cursorOf);
	const counts = list.page?.counts;

	return (
		<>
			<PageHeader title="Deliveries" description="Every push Hato handed to Apple, with Apple's answer. Counts cover the last 7 days." />
			<div role="radiogroup" aria-label="Result" className="grid grid-cols-2 gap-3 lg:grid-cols-4">
				{TILES.map((tile) => (
					<button
						key={tile.key}
						role="radio"
						aria-checked={result === tile.key}
						onClick={() => setResult(tile.key)}
						className={cn('rounded-lg border bg-card p-3 text-left transition-colors hover:border-border-strong', result === tile.key && 'border-tn-blue/60 bg-tn-blue/5')}
					>
						<div className="flex items-center gap-1.5 text-xs text-muted-foreground">
							{tile.key && <span aria-hidden className="size-2 rounded-full" style={{background: toneColor[statusTone(tile.key)]}} />}
							{tile.label}
						</div>
						<div className="mt-1 text-xl font-semibold tabular-nums">{counts ? formatNumber(tile.count(counts)) : '—'}</div>
					</button>
				))}
			</div>
			{counts && counts.rateLimited > 0 && <p className="mt-2 text-xs text-muted-foreground">{formatNumber(counts.rateLimited)} pushes were rate-limited and never reached Apple.</p>}

			<div className="mt-5 mb-3 flex flex-wrap items-center gap-2">
				<AppFilter value={app} onChange={setApp} />
				<label className="relative">
					<span className="sr-only">Ticket ID</span>
					<Search aria-hidden className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
					<Input value={ticket} onChange={(e) => setTicket(e.target.value)} placeholder="Ticket ID" className={cn('h-8 w-48 bg-card pl-8 text-xs', ticket && 'font-mono')} />
				</label>
			</div>

			{list.error !== undefined && <ErrorNotice error={list.error} />}
			<DataTable
				loading={!list.rows}
				rows={list.rows}
				rowKey={(d) => String(d.id)}
				onRowClick={setSelected}
				selected={selected && String(selected.id)}
				empty={<EmptyState icon={Send} title={result || app || ticket ? 'No deliveries match' : 'No deliveries yet'} description={result || app || ticket ? 'Change the filters to see more.' : 'Pushes appear here once a server sends one with a ticket.'} />}
				columns={[
					{header: 'Result', cell: (d) => <StatusBadge status={d.result} />},
					{header: 'App', cell: (d) => d.appName},
					{header: 'Ticket', className: 'hidden sm:table-cell', cell: (d) => <span className="font-mono text-xs text-dim">{shortId(d.ticketId)}</span>},
					{header: "Apple's reason", className: 'hidden md:table-cell', cell: (d) => <span className="text-xs text-muted-foreground">{d.reason ?? '—'}</span>},
					{header: 'Size', className: 'hidden sm:table-cell text-right tabular-nums', cell: (d) => formatBytes(d.payloadSize)},
					{header: 'Time', className: 'text-right', cell: (d) => <RelativeTime unix={d.createdAt} className="text-xs text-dim" />},
				]}
			/>
			{list.more && <div className="mt-3 flex justify-center"><Button variant="outline" size="sm" onClick={list.loadMore}>Load more</Button></div>}
			<Detail delivery={selected} onClose={() => setSelected(undefined)} />
		</>
	);
}
