import {useEffect, useMemo, useState} from 'react';
import {createBrowserRouter, RouterProvider} from 'react-router';
import {Loader2} from 'lucide-react';
import {toast} from 'sonner';
import {ApiError, http, onUnauthorized} from '@/lib/api';
import {AppShell} from '@/components/AppShell';
import {ErrorNotice} from '@/components/ErrorNotice';
import {EmptyState} from '@/components/EmptyState';
import {LoginPage} from '@/pages/LoginPage';
import {SetupPage} from '@/pages/SetupPage';
import {OverviewPage} from '@/pages/OverviewPage';
import {DeliveriesPage} from '@/pages/DeliveriesPage';
import {TicketsPage} from '@/pages/TicketsPage';
import {AppsPage} from '@/pages/AppsPage';
import {SettingsPage} from '@/pages/SettingsPage';

type AuthState = {setup: boolean; authenticated: boolean};

const Spinner = () => <div className="grid min-h-dvh place-items-center"><Loader2 aria-label="Loading" className="size-5 animate-spin text-muted-foreground" /></div>;

export function App() {
	const [auth, setAuth] = useState<AuthState>();
	const [error, setError] = useState<unknown>();
	const signedOut = () => setAuth({setup: false, authenticated: false});
	// A 401 means the session had ended already, and the 401 handler shows the sign-in page.
	const logout = () => http.post('/api/logout').then(signedOut, (err: Error) => {
		if (!(err instanceof ApiError && err.status === 401)) toast.error(`Still signed in: ${err.message}. Try again.`);
	});

	useEffect(() => {
		http.get<AuthState>('/api/state').then(setAuth, setError);
		onUnauthorized(signedOut);
	}, []);

	const router = useMemo(() => createBrowserRouter([
		{
			element: <AppShell onLogout={logout} />,
			errorElement: <div className="p-6"><ErrorNotice error={new Error('This page failed to render.')} /></div>,
			children: [
				{path: '/', element: <OverviewPage />},
				{path: '/deliveries', element: <DeliveriesPage />},
				{path: '/tickets', element: <TicketsPage />},
				{path: '/apps', element: <AppsPage />},
				{path: '/settings', element: <SettingsPage />},
				{path: '*', element: <EmptyState title="Page not found" description="Use the sidebar to pick a page." />},
			],
		},
	]), []);

	if (error) return <div className="p-6"><ErrorNotice error={error} /></div>;
	if (!auth) return <Spinner />;
	if (auth.setup) return <SetupPage onDone={() => setAuth({setup: false, authenticated: true})} />;
	if (!auth.authenticated) return <LoginPage onDone={() => setAuth({setup: false, authenticated: true})} />;
	return <RouterProvider router={router} />;
}
