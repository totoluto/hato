import type {ReactNode} from 'react';
import {LogoMark} from './Logo';

/** Centred card for setup and sign-in. */
export function AuthCard({title, subtitle, children}: {title: string; subtitle: string; children: ReactNode}) {
	return (
		<main className="grid min-h-dvh place-items-center bg-sidebar p-4">
			<div className="w-full max-w-sm rounded-xl border bg-card p-6 shadow-2xl shadow-black/30">
				<div className="mb-6 flex items-center gap-3">
					<LogoMark className="size-9" />
					<div>
						<h1 className="text-lg font-semibold">{title}</h1>
						<p className="text-xs text-muted-foreground">{subtitle}</p>
					</div>
				</div>
				{children}
			</div>
		</main>
	);
}

/** Six-digit code input: numeric keyboard on phones, autofill from password managers. */
export function codeInputProps(value: string, onChange: (value: string) => void) {
	return {
		inputMode: 'numeric' as const,
		autoComplete: 'one-time-code',
		pattern: '[0-9]{6}',
		maxLength: 6,
		required: true,
		value,
		onChange: (e: {target: {value: string}}) => onChange(e.target.value.replace(/\D/g, '')),
		className: 'font-mono text-center text-lg tracking-[0.5em]',
	};
}
