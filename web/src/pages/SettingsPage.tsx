import {useEffect, useState} from 'react';
import {Bell, KeyRound, Loader2, LogOut, Monitor, ShieldCheck} from 'lucide-react';
import {PageHeader} from '@/components/PageHeader';
import {ErrorNotice} from '@/components/ErrorNotice';
import {Field} from '@/components/Field';
import {codeInputProps} from '@/components/AuthCard';
import {Pill} from '@/components/Pill';
import {RelativeTime} from '@/components/RelativeTime';
import {Button} from '@/components/ui/button';
import {Input} from '@/components/ui/input';
import {Select, SelectContent, SelectItem, SelectTrigger, SelectValue} from '@/components/ui/select';
import {http, showSignIn} from '@/lib/api';
import {attempt} from '@/lib/notify';
import {useApi} from '@/lib/useApi';
import {deviceLabel} from '@/lib/utils';
import type {Session, Settings, SettingsView} from '@/lib/types';

function Section({title, description, icon: Icon, children}: {title: string; description: React.ReactNode; icon: typeof Bell; children: React.ReactNode}) {
	return (
		<section className="grid gap-4 border-b py-6 first:pt-0 last:border-0 lg:grid-cols-[18rem_1fr] lg:gap-10">
			<div>
				<h2 className="flex items-center gap-2 text-sm font-medium text-foreground"><Icon aria-hidden className="size-4 text-tn-blue" />{title}</h2>
				<p className="mt-1 text-xs text-muted-foreground">{description}</p>
			</div>
			<div className="min-w-0">{children}</div>
		</section>
	);
}

function Row({label, children}: {label: string; children: React.ReactNode}) {
	return <div className="flex items-center justify-between gap-4 border-b py-2.5 text-sm last:border-0"><span className="text-muted-foreground">{label}</span><span className="min-w-0 text-right text-foreground">{children}</span></div>;
}

function AlertsForm({initial, onSaved}: {initial: Settings; onSaved: () => void}) {
	const [form, setForm] = useState(initial);
	// The saved URL never comes back (it holds the webhook's secret): empty keeps it, "Remove" clears it.
	const [url, setUrl] = useState('');
	const [remove, setRemove] = useState(false);
	const [busy, setBusy] = useState(false);
	useEffect(() => { setForm(initial); setUrl(''); setRemove(false); }, [initial]);
	const dirty = url !== '' || remove || JSON.stringify(form) !== JSON.stringify(initial);
	async function save() {
		setBusy(true);
		const {alertFormat, deliveryRetentionDays} = form;
		const alertWebhookUrl = remove ? '' : url.trim() || undefined;
		if (await attempt(() => http.put('/api/settings', {alertWebhookUrl, alertFormat, deliveryRetentionDays}), 'Settings saved')) onSaved();
		setBusy(false);
	}
	const hint = remove ? 'Removed when you save.' : initial.alertWebhookSet ? 'A URL is saved. Enter a new one to replace it.' : 'A Discord webhook, an ntfy topic URL or any endpoint that takes JSON. Leave empty to only log alerts.';
	return (
		<form className="grid gap-4 rounded-lg border bg-card p-4" onSubmit={(e) => { e.preventDefault(); save(); }}>
			<div className="grid gap-4 sm:grid-cols-[1fr_10rem]">
				<Field label="Webhook URL" hint={hint}>
					{(id) => (
						<div className="flex gap-2">
							<Input id={id} type="url" value={url} disabled={remove} onChange={(e) => setUrl(e.target.value)} placeholder={initial.alertWebhookSet ? 'Saved' : 'https://ntfy.sh/your-topic'} spellCheck={false} />
							{initial.alertWebhookSet && <Button type="button" variant="outline" onClick={() => { setRemove(!remove); setUrl(''); }}>{remove ? 'Keep' : 'Remove'}</Button>}
						</div>
					)}
				</Field>
				<Field label="Format">
					{(id) => (
						<Select value={form.alertFormat} onValueChange={(v) => setForm({...form, alertFormat: v as Settings['alertFormat']})}>
							<SelectTrigger id={id} className="w-full"><SelectValue /></SelectTrigger>
							<SelectContent>
								<SelectItem value="discord">Discord</SelectItem>
								<SelectItem value="ntfy">ntfy</SelectItem>
								<SelectItem value="json">JSON</SelectItem>
							</SelectContent>
						</Select>
					)}
				</Field>
			</div>
			<Field label="Keep deliveries for (days)" hint="Daily statistics are kept for a year." className="sm:w-56">
				{(id) => <Input id={id} type="number" min={1} max={365} required value={form.deliveryRetentionDays} onChange={(e) => setForm({...form, deliveryRetentionDays: Number(e.target.value)})} />}
			</Field>
			<div className="flex flex-wrap justify-end gap-2">
				<Button type="button" variant="outline" disabled={dirty || !initial.alertWebhookSet} title={dirty ? 'Save first' : undefined} onClick={() => attempt(() => http.post('/api/settings/test-alert'), 'Test alert sent')}>Send test alert</Button>
				<Button type="submit" disabled={busy || !dirty}>{busy && <Loader2 className="animate-spin" />}Save</Button>
			</div>
		</form>
	);
}

function Sessions() {
	const {data, error, reload} = useApi<Session[]>('/api/sessions');
	if (error) return <ErrorNotice error={error} />;
	return (
		<ul className="divide-y rounded-lg border bg-card">
			{data?.map((s) => (
				<li key={s.id} className="flex items-center gap-3 px-4 py-3">
					<Monitor aria-hidden className="size-4 shrink-0 text-muted-foreground" />
					<div className="min-w-0 flex-1">
						<div className="flex items-center gap-2 text-sm text-foreground">{deviceLabel(s.userAgent)}{s.current && <Pill tone="green">This browser</Pill>}</div>
						<div className="text-xs text-muted-foreground">Signed in <RelativeTime unix={s.createdAt} /> · active <RelativeTime unix={s.lastSeenAt} /></div>
					</div>
					{!s.current && <Button variant="ghost" size="sm" onClick={async () => (await attempt(() => http.del(`/api/sessions/${s.id}`), 'Session ended')) && reload()}><LogOut />End</Button>}
				</li>
			))}
		</ul>
	);
}

function PasswordForm() {
	const [form, setForm] = useState({currentPassword: '', newPassword: '', code: ''});
	const [busy, setBusy] = useState(false);
	async function save() {
		setBusy(true);
		if (await attempt(() => http.post('/api/password', form), 'Password changed. Sign in with the new password.')) showSignIn();
		else setBusy(false);
	}
	return (
		<form className="grid gap-4 rounded-lg border bg-card p-4 sm:grid-cols-3" onSubmit={(e) => { e.preventDefault(); save(); }}>
			<input type="text" name="username" autoComplete="username" value="admin" readOnly hidden />
			<Field label="Current password">{(id) => <Input id={id} type="password" autoComplete="current-password" required value={form.currentPassword} onChange={(e) => setForm({...form, currentPassword: e.target.value})} />}</Field>
			<Field label="New password" hint="At least 12 characters.">{(id) => <Input id={id} type="password" autoComplete="new-password" required minLength={12} value={form.newPassword} onChange={(e) => setForm({...form, newPassword: e.target.value})} />}</Field>
			<Field label="Authenticator code">{(id) => <Input id={id} {...codeInputProps(form.code, (code) => setForm({...form, code}))} className="font-mono tracking-[0.3em]" />}</Field>
			<div className="flex justify-end sm:col-span-3"><Button type="submit" disabled={busy}>{busy && <Loader2 className="animate-spin" />}Change password</Button></div>
		</form>
	);
}

export function SettingsPage() {
	const {data, error, reload} = useApi<SettingsView>('/api/settings');
	if (error) return <ErrorNotice error={error} />;
	return (
		<>
			<PageHeader title="Settings" />
			<Section title="Alerts and retention" icon={Bell} description="Hato tells you when Apple rejects its key, when an app's pushes keep failing and when sign-ins get blocked.">
				{data && <AlertsForm initial={data.settings} onSaved={reload} />}
			</Section>
			<Section title="Apple key" icon={KeyRound} description={<>Set on the server (<code className="font-mono">HATO_APNS_*</code>), never in this page, so a stolen session can't replace it.</>}>
				<div className="rounded-lg border bg-card px-4">
					{data?.apns ? <><Row label="Key ID"><span className="font-mono">{data.apns.keyId}</span></Row><Row label="Team ID"><span className="font-mono">{data.apns.teamId}</span></Row></> : <Row label="Status"><Pill tone="red">Not configured</Pill></Row>}
					<Row label="Public URL"><span className="font-mono text-xs">{data?.publicUrl}</span></Row>
					<Row label="Ticket key">
						<span className="font-mono">{data?.ticketKeyId}</span>
						{data && data.ticketKeys > 1 && <span className="ml-2 text-xs text-muted-foreground">+{data.ticketKeys - 1} older still accepted</span>}
					</Row>
				</div>
				<p className="mt-2 text-xs text-muted-foreground">To rotate the ticket key, put a new key first in <code className="font-mono">HATO_TICKET_KEYS</code> and restart. Remove the old one after 90 days, when all its tickets have expired.</p>
			</Section>
			<Section title="Sessions" icon={Monitor} description="Browsers signed in as the admin. Sessions end after 1 hour without activity, or 12 hours at most.">
				<Sessions />
			</Section>
			<Section title="Password" icon={ShieldCheck} description={<>Lost the password or the authenticator? Run <code className="font-mono">hato reset-admin</code> on the server and set up again.</>}>
				<PasswordForm />
			</Section>
		</>
	);
}
