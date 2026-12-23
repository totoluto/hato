import {useState} from 'react';
import {AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle, AlertDialogTrigger} from '@/components/ui/alert-dialog';
import {buttonVariants} from '@/components/ui/button';

/** Confirmation for destructive or expensive actions. `onConfirm` may return a promise; the dialog closes when it settles. */
export function ConfirmDialog({trigger, title, description, confirmLabel = 'Confirm', destructive = true, onConfirm}: {
	trigger: React.ReactNode;
	title: string;
	description: React.ReactNode;
	confirmLabel?: string;
	destructive?: boolean;
	onConfirm: () => unknown;
}) {
	const [open, setOpen] = useState(false);
	const [busy, setBusy] = useState(false);
	return (
		<AlertDialog open={open} onOpenChange={setOpen}>
			<AlertDialogTrigger asChild>{trigger}</AlertDialogTrigger>
			<AlertDialogContent>
				<AlertDialogHeader>
					<AlertDialogTitle>{title}</AlertDialogTitle>
					<AlertDialogDescription asChild><div className="text-sm text-dim">{description}</div></AlertDialogDescription>
				</AlertDialogHeader>
				<AlertDialogFooter>
					<AlertDialogCancel>Cancel</AlertDialogCancel>
					<AlertDialogAction
						disabled={busy}
						className={buttonVariants({variant: destructive ? 'destructive' : 'default'})}
						onClick={async (e) => {
							e.preventDefault();
							setBusy(true);
							try {
								await onConfirm();
								setOpen(false);
							} finally {
								setBusy(false);
							}
						}}
					>
						{confirmLabel}
					</AlertDialogAction>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	);
}
