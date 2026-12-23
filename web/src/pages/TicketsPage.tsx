import {useState} from 'react';
import {Ban, Ticket as TicketIcon} from 'lucide-react';
import {PageHeader} from '@/components/PageHeader';
import {DataTable} from '@/components/DataTable';
import {EmptyState} from '@/components/EmptyState';
import {ErrorNotice} from '@/components/ErrorNotice';
import {ConfirmDialog} from '@/components/ConfirmDialog';
import {AppFilter} from '@/components/AppFilter';
import {Pill, StatusBadge} from '@/components/Pill';
import {RelativeTime} from '@/components/RelativeTime';
import {Button} from '@/components/ui/button';
import {Tabs, TabsList, TabsTrigger} from '@/components/ui/tabs';
import {http, qs} from '@/lib/api';
import {attempt} from '@/lib/notify';
import {usePaged} from '@/lib/usePaged';
import {formatNumber, shortId} from '@/lib/utils';
import {TICKET_STATUSES, type Ticket} from '@/lib/types';

const rowsOf = (page: Ticket[]) => page;
const cursorOf = (row: Ticket) => row.cursor;

export function TicketsPage() {
	const [app, setApp] = useState('');
	const [status, setStatus] = useState('');
	const list = usePaged<Ticket>(`/api/tickets${qs({app, status})}`, rowsOf, cursorOf);

	return (
		<>
			<PageHeader title="Tickets" description="One ticket per app install. The device token is sealed inside the ticket; Hato keeps only what you see here." />
			<div className="mb-3 flex flex-wrap items-center gap-2">
				<Tabs value={status || 'all'} onValueChange={(v) => setStatus(v === 'all' ? '' : v)}>
					<TabsList>
						<TabsTrigger value="all">All</TabsTrigger>
						{TICKET_STATUSES.map((s) => <TabsTrigger key={s} value={s} className="capitalize">{s}</TabsTrigger>)}
					</TabsList>
				</Tabs>
				<AppFilter value={app} onChange={setApp} />
			</div>
			{list.error !== undefined && <ErrorNotice error={list.error} />}
			<DataTable
				loading={!list.rows}
				rows={list.rows}
				rowKey={(t) => t.id}
				empty={<EmptyState icon={TicketIcon} title="No tickets" description={status || app ? 'No tickets match these filters.' : 'An app gets a ticket when it registers its device with Hato.'} />}
				columns={[
					{header: 'Ticket', cell: (t) => <span className="font-mono text-xs text-foreground" title={t.id}>{shortId(t.id)}</span>},
					{header: 'App', cell: (t) => t.appName},
					{header: 'Environment', className: 'hidden md:table-cell', cell: (t) => <Pill tone={t.environment === 'production' ? 'blue' : 'magenta'}>{t.environment === 'production' ? 'Production' : 'Sandbox'}</Pill>},
					{header: 'Status', cell: (t) => <StatusBadge status={t.status} />},
					{header: 'Issued', className: 'hidden lg:table-cell', cell: (t) => <RelativeTime unix={t.issuedAt} className="text-xs text-dim" />},
					{header: 'Expires', className: 'hidden lg:table-cell', cell: (t) => <RelativeTime unix={t.expiresAt} className="text-xs text-dim" />},
					{header: 'Last push', className: 'hidden sm:table-cell', cell: (t) => <RelativeTime unix={t.lastUsedAt} className="text-xs text-dim" />},
					{header: 'Pushes', className: 'text-right tabular-nums', cell: (t) => formatNumber(t.pushCount)},
					{
						header: <span className="sr-only">Actions</span>,
						className: 'w-10 text-right',
						cell: (t) => t.status === 'active' && (
							<ConfirmDialog
								trigger={<Button variant="ghost" size="icon-sm" aria-label={`Revoke ticket ${shortId(t.id)}`} title="Revoke"><Ban className="text-tn-red" /></Button>}
								title={`Revoke ticket ${shortId(t.id)}?`}
								description={<>Pushes from <strong>{t.appName}</strong>'s server to this device stop at once. The app gets a new ticket the next time it registers.</>}
								confirmLabel="Revoke"
								onConfirm={async () => (await attempt(() => http.post(`/api/tickets/${t.id}/revoke`), 'Ticket revoked')) && list.reload()}
							/>
						),
					},
				]}
			/>
			{list.more && <div className="mt-3 flex justify-center"><Button variant="outline" size="sm" onClick={list.loadMore}>Load more</Button></div>}
		</>
	);
}
