import {useEffect, useState} from 'react';
import {useSearchParams} from 'react-router';
import {Loader2, Plus, Smartphone, Trash2} from 'lucide-react';
import {PageHeader} from '@/components/PageHeader';
import {DataTable} from '@/components/DataTable';
import {EmptyState} from '@/components/EmptyState';
import {ErrorNotice} from '@/components/ErrorNotice';
import {ConfirmDialog} from '@/components/ConfirmDialog';
import {Field} from '@/components/Field';
import {Pill} from '@/components/Pill';
import {Button} from '@/components/ui/button';
import {Input} from '@/components/ui/input';
import {Switch} from '@/components/ui/switch';
import {Checkbox} from '@/components/ui/checkbox';
import {Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle} from '@/components/ui/sheet';
import {http} from '@/lib/api';
import {attempt} from '@/lib/notify';
import {useApi} from '@/lib/useApi';
import {formatNumber} from '@/lib/utils';
import type {App, AppInput} from '@/lib/types';

const EMPTY: AppInput = {
	bundleId: '', name: '', allowProduction: true, allowSandbox: true, bannerTitle: '', bannerBody: 'New notification',
	ticketLimitHour: 60, appLimitMinute: 600, attestRequired: false, enabled: true,
};

function toInput(app: App): AppInput {
	const {id: _id, createdAt: _created, sent7d: _sent, activeTickets: _tickets, ...input} = app;
	return input;
}

function Toggle({label, hint, checked, onChange}: {label: string; hint: string; checked: boolean; onChange: (v: boolean) => void}) {
	return (
		<label className="flex items-start justify-between gap-4 rounded-md border bg-background/40 p-3">
			<span className="grid gap-0.5">
				<span className="text-sm text-foreground">{label}</span>
				<span className="text-xs text-muted-foreground">{hint}</span>
			</span>
			<Switch checked={checked} onCheckedChange={onChange} />
		</label>
	);
}

function AppSheet({app, open, onClose, onSaved}: {app?: App; open: boolean; onClose: () => void; onSaved: () => void}) {
	const [form, setForm] = useState<AppInput>(EMPTY);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<unknown>();
	useEffect(() => {
		if (open) {
			setForm(app ? toInput(app) : EMPTY);
			setError(undefined);
		}
	}, [open, app]);
	const set = <K extends keyof AppInput>(key: K, value: AppInput[K]) => setForm((f) => ({...f, [key]: value}));

	async function save() {
		setBusy(true);
		setError(undefined);
		try {
			if (app) await http.patch(`/api/apps/${app.id}`, form);
			else await http.post('/api/apps', form);
			onSaved();
			onClose();
		} catch (err) {
			setError(err);
		} finally {
			setBusy(false);
		}
	}

	return (
		<Sheet open={open} onOpenChange={(o) => !o && onClose()}>
			<SheetContent className="w-full overflow-y-auto sm:max-w-lg">
				<SheetHeader>
					<SheetTitle>{app ? `Edit ${app.name}` : 'Register app'}</SheetTitle>
					<SheetDescription>Devices of this app can register for tickets. Apple routes pushes by the bundle ID.</SheetDescription>
				</SheetHeader>
				<form id="app-form" className="grid gap-4 px-4" onSubmit={(e) => { e.preventDefault(); save(); }}>
					<div className="grid gap-4 sm:grid-cols-2">
						<Field label="Name">{(id) => <Input id={id} required maxLength={80} value={form.name} onChange={(e) => set('name', e.target.value)} placeholder="Turtle Ops" />}</Field>
						<Field label="Bundle ID">{(id) => <Input id={id} required className="font-mono" value={form.bundleId} onChange={(e) => set('bundleId', e.target.value)} placeholder="ch.example.app" spellCheck={false} />}</Field>
					</div>

					<fieldset className="grid gap-2">
						<legend className="mb-1.5 text-xs text-dim">Environments</legend>
						<div className="flex flex-wrap gap-4 text-sm">
							<label className="flex items-center gap-2"><Checkbox checked={form.allowProduction} onCheckedChange={(v) => set('allowProduction', v === true)} />Production <span className="text-xs text-muted-foreground">(App Store, TestFlight)</span></label>
							<label className="flex items-center gap-2"><Checkbox checked={form.allowSandbox} onCheckedChange={(v) => set('allowSandbox', v === true)} />Sandbox <span className="text-xs text-muted-foreground">(Xcode builds)</span></label>
						</div>
					</fieldset>

					<div className="grid gap-3 rounded-lg border p-3">
						<p className="text-xs text-dim">Fallback banner, shown when the phone can't decrypt a push. Keep it neutral: it passes Apple's servers in clear text.</p>
						<div className="grid gap-3 sm:grid-cols-2">
							<Field label="Title">{(id) => <Input id={id} required maxLength={60} value={form.bannerTitle} onChange={(e) => set('bannerTitle', e.target.value)} placeholder="Turtle Ops" />}</Field>
							<Field label="Text">{(id) => <Input id={id} required maxLength={120} value={form.bannerBody} onChange={(e) => set('bannerBody', e.target.value)} />}</Field>
						</div>
						<div aria-hidden className="rounded-xl bg-[#2a2d3d] p-3 shadow-inner">
							<div className="flex items-center gap-2 text-[11px] text-dim"><span className="size-4 rounded bg-raised" /><span className="uppercase">{form.name || 'App'}</span><span className="ml-auto">now</span></div>
							<div className="mt-1 text-sm font-semibold text-foreground">{form.bannerTitle || 'Title'}</div>
							<div className="text-sm text-dim">{form.bannerBody || 'Text'}</div>
						</div>
					</div>

					<div className="grid gap-4 sm:grid-cols-2">
						<Field label="Pushes per device and hour">{(id) => <Input id={id} type="number" min={1} max={10000} required value={form.ticketLimitHour} onChange={(e) => set('ticketLimitHour', Number(e.target.value))} />}</Field>
						<Field label="Pushes per minute, whole app">{(id) => <Input id={id} type="number" min={1} max={100000} required value={form.appLimitMinute} onChange={(e) => set('appLimitMinute', Number(e.target.value))} />}</Field>
					</div>

					<Toggle label="Require App Attest" hint="Only the genuine app on a real device can register. Not supported by this Hato version yet." checked={form.attestRequired} onChange={(v) => set('attestRequired', v)} />
					<Toggle label="Enabled" hint="When off, registrations and pushes for this app are refused." checked={form.enabled} onChange={(v) => set('enabled', v)} />
					{error !== undefined && <ErrorNotice error={error} />}
				</form>
				<SheetFooter className="flex-row flex-wrap justify-between gap-2">
					{app ? (
						<ConfirmDialog
							trigger={<Button type="button" variant="ghost" className="text-tn-red"><Trash2 />Delete app</Button>}
							title={`Delete ${app.name}?`}
							description="Its tickets, deliveries and statistics are deleted. Installed apps stop receiving pushes until the app is registered again."
							confirmLabel="Delete"
							onConfirm={async () => (await attempt(() => http.del(`/api/apps/${app.id}`), 'App deleted')) && (onSaved(), onClose())}
						/>
					) : <span />}
					<div className="flex gap-2">
						<Button type="button" variant="outline" onClick={onClose}>Cancel</Button>
						<Button type="submit" form="app-form" disabled={busy}>{busy && <Loader2 className="animate-spin" />}{app ? 'Save' : 'Register app'}</Button>
					</div>
				</SheetFooter>
			</SheetContent>
		</Sheet>
	);
}

export function AppsPage() {
	const {data, error, loading, reload} = useApi<App[]>('/api/apps');
	const [params, setParams] = useSearchParams();
	const [editing, setEditing] = useState<App>();
	const creating = params.get('new') === '1';
	const close = () => {
		setEditing(undefined);
		if (creating) setParams({});
	};
	const register = <Button size="sm" onClick={() => setParams({new: '1'})}><Plus />Register app</Button>;

	return (
		<>
			<PageHeader title="Apps" description="iOS apps whose devices may register with Hato. One Apple key covers all apps of your team." actions={data?.length ? register : undefined} />
			{error !== undefined && <ErrorNotice error={error} />}
			<DataTable
				loading={loading}
				rows={data}
				rowKey={(a) => String(a.id)}
				onRowClick={setEditing}
				empty={<EmptyState icon={Smartphone} title="No apps yet" description="Register the bundle ID of an iOS app so its devices can get tickets." action={register} />}
				columns={[
					{header: 'App', cell: (a) => <div><div className="font-medium text-foreground">{a.name}</div><div className="font-mono text-xs text-muted-foreground">{a.bundleId}</div></div>},
					{header: 'Environments', className: 'hidden md:table-cell', cell: (a) => <div className="flex gap-1">{a.allowProduction && <Pill tone="blue">Production</Pill>}{a.allowSandbox && <Pill tone="magenta">Sandbox</Pill>}</div>},
					{header: 'Status', cell: (a) => a.enabled ? <Pill tone="green">Enabled</Pill> : <Pill tone="muted">Disabled</Pill>},
					{header: 'Pushes, 7 days', className: 'text-right tabular-nums', cell: (a) => formatNumber(a.sent7d)},
					{header: 'Active tickets', className: 'hidden sm:table-cell text-right tabular-nums', cell: (a) => formatNumber(a.activeTickets)},
					{header: 'Limits', className: 'hidden lg:table-cell text-right', cell: (a) => <span className="text-xs text-dim">{formatNumber(a.ticketLimitHour)}/h per device · {formatNumber(a.appLimitMinute)}/min</span>},
				]}
			/>
			<AppSheet app={editing} open={creating || !!editing} onClose={close} onSaved={reload} />
		</>
	);
}
