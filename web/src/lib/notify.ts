import {toast} from 'sonner';

/** Runs an action and reports failure as a toast; returns whether it worked. */
export async function attempt(action: () => Promise<unknown>, success?: string) {
	try {
		await action();
		if (success) toast.success(success);
		return true;
	} catch (error) {
		toast.error(error instanceof Error ? error.message : 'Request failed');
		return false;
	}
}
