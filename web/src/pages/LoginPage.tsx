import {useRef, useState} from 'react';
import {ArrowLeft, Loader2} from 'lucide-react';
import {Button} from '@/components/ui/button';
import {Input} from '@/components/ui/input';
import {Field} from '@/components/Field';
import {ErrorNotice} from '@/components/ErrorNotice';
import {AuthCard, codeInputProps} from '@/components/AuthCard';
import {ApiError, http} from '@/lib/api';

/** One admin, so no username: the password first, then the authenticator code. Both are checked together. */
export function LoginPage({onDone}: {onDone: () => void}) {
	const [password, setPassword] = useState('');
	const [code, setCode] = useState('');
	const [step, setStep] = useState<'password' | 'code'>('password');
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<unknown>();
	const passwordRef = useRef<HTMLInputElement>(null);

	async function submit() {
		setBusy(true);
		setError(undefined);
		try {
			await http.post('/api/login', {password, code});
			onDone();
		} catch (err) {
			setError(err);
			setCode('');
			// Wrong password or code: start over at the password, the answer doesn't say which was wrong.
			if (!(err instanceof ApiError && err.status === 429)) {
				setStep('password');
				setPassword('');
				setTimeout(() => passwordRef.current?.focus());
			}
		} finally {
			setBusy(false);
		}
	}

	return (
		<AuthCard title="Sign in to Hato" subtitle="Push relay administration">
			<form
				className="grid gap-4"
				onSubmit={(e) => {
					e.preventDefault();
					if (step === 'password') setStep('code');
					else submit();
				}}
			>
				{/* Lets password managers file the password under one account. */}
				<input type="text" name="username" autoComplete="username" value="admin" readOnly hidden />
				{step === 'password' ? (
					<Field label="Password">{(id) => <Input id={id} ref={passwordRef} type="password" autoComplete="current-password" required autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />}</Field>
				) : (
					<Field label="Authenticator code" hint="The 6-digit code from your authenticator app.">
						{(id) => <Input id={id} autoFocus {...codeInputProps(code, setCode)} />}
					</Field>
				)}
				{error !== undefined && <ErrorNotice error={error} />}
				<Button type="submit" disabled={busy}>{busy && <Loader2 className="animate-spin" />}{step === 'password' ? 'Continue' : 'Sign in'}</Button>
				{step === 'code' && (
					<Button type="button" variant="ghost" onClick={() => { setStep('password'); setCode(''); }}><ArrowLeft />Back</Button>
				)}
			</form>
		</AuthCard>
	);
}
