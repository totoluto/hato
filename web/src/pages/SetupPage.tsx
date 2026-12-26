import {useState} from 'react';
import {Loader2} from 'lucide-react';
import {Button} from '@/components/ui/button';
import {Input} from '@/components/ui/input';
import {Field} from '@/components/Field';
import {ErrorNotice} from '@/components/ErrorNotice';
import {AuthCard, codeInputProps} from '@/components/AuthCard';
import {QrCode} from '@/components/QrCode';
import {http} from '@/lib/api';
import type {TotpSetup} from '@/lib/types';

const MIN_PASSWORD = 12;

/** First start: a setup token from `hato setup-token`, then password and authenticator. */
export function SetupPage({onDone}: {onDone: () => void}) {
	const [token, setToken] = useState('');
	const [totp, setTotp] = useState<TotpSetup>();
	const [password, setPassword] = useState('');
	const [repeat, setRepeat] = useState('');
	const [code, setCode] = useState('');
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<unknown>();

	async function run(action: () => Promise<void>) {
		setBusy(true);
		setError(undefined);
		try {
			await action();
		} catch (err) {
			setError(err);
		} finally {
			setBusy(false);
		}
	}

	const mismatch = repeat.length > 0 && repeat !== password;
	return (
		<AuthCard title="Set up Hato" subtitle={totp ? 'Step 2 of 2: password and authenticator' : 'Step 1 of 2: prove you run this server'}>
			{!totp ? (
				<form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); run(async () => setTotp(await http.post<TotpSetup>('/api/setup/totp', {token}))); }}>
					<p className="text-sm text-dim">Get a one-time setup token on the server with <code className="rounded bg-raised px-1 font-mono text-xs">sudo -u hato hato setup-token</code> (Docker: <code className="rounded bg-raised px-1 font-mono text-xs">docker compose exec hato /hato setup-token</code>). It works for an hour.</p>
					<Field label="Setup token">{(id) => <Input id={id} required autoFocus autoComplete="off" spellCheck={false} className="font-mono" value={token} onChange={(e) => setToken(e.target.value)} />}</Field>
					{error !== undefined && <ErrorNotice error={error} />}
					<Button type="submit" disabled={busy}>{busy && <Loader2 className="animate-spin" />}Continue</Button>
				</form>
			) : (
				<form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); run(async () => { await http.post('/api/setup', {token, password, code}); onDone(); }); }}>
					<input type="text" name="username" autoComplete="username" value="admin" readOnly hidden />
					<Field label="Password" hint={`At least ${MIN_PASSWORD} characters. There is no username: this is the only account.`}>
						{(id) => <Input id={id} type="password" autoComplete="new-password" required minLength={MIN_PASSWORD} autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />}
					</Field>
					<Field label="Repeat password" hint={mismatch ? <span className="text-tn-red">The passwords don't match.</span> : undefined}>
						{(id) => <Input id={id} type="password" autoComplete="new-password" required aria-invalid={mismatch} value={repeat} onChange={(e) => setRepeat(e.target.value)} />}
					</Field>
					<div className="grid gap-3 rounded-lg border bg-background/40 p-3">
						<p className="text-sm text-dim">Scan with an authenticator app (Aegis, 2FAS, 1Password, ...).</p>
						<QrCode rows={totp.qr} />
						<details className="text-xs text-muted-foreground">
							<summary className="cursor-pointer">Can't scan? Enter the key manually</summary>
							<code className="mt-2 block rounded bg-popover p-2 font-mono break-all text-foreground">{totp.secret.match(/.{1,4}/g)?.join(' ')}</code>
						</details>
					</div>
					<Field label="Authenticator code">{(id) => <Input id={id} {...codeInputProps(code, setCode)} />}</Field>
					{error !== undefined && <ErrorNotice error={error} />}
					<Button type="submit" disabled={busy || mismatch || password.length < MIN_PASSWORD}>{busy && <Loader2 className="animate-spin" />}Finish setup</Button>
				</form>
			)}
		</AuthCard>
	);
}
