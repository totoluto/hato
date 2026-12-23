import {useState} from 'react';
import {Link, NavLink, Outlet, useLocation} from 'react-router';
import {LayoutDashboard, LogOut, Menu, Send, Settings, Smartphone, Ticket, type LucideIcon} from 'lucide-react';
import {Sheet, SheetContent, SheetTitle} from '@/components/ui/sheet';
import {Button} from '@/components/ui/button';
import {cn} from '@/lib/utils';
import {LogoMark} from './Logo';

export const NAV: {to: string; label: string; icon: LucideIcon}[] = [
	{to: '/', label: 'Overview', icon: LayoutDashboard},
	{to: '/deliveries', label: 'Deliveries', icon: Send},
	{to: '/tickets', label: 'Tickets', icon: Ticket},
	{to: '/apps', label: 'Apps', icon: Smartphone},
	{to: '/settings', label: 'Settings', icon: Settings},
];

function Sidebar({onNavigate, onLogout}: {onNavigate?: () => void; onLogout: () => void}) {
	return (
		<div className="flex h-full flex-col gap-5 bg-sidebar p-3">
			<Link to="/" onClick={onNavigate} className="flex items-center gap-2 px-1 pt-1 font-semibold text-foreground">
				<LogoMark />
				Hato
				<span className="rounded border border-border-strong px-1.5 text-[10px] font-medium text-muted-foreground">push relay</span>
			</Link>
			<nav aria-label="Main" className="flex-1">
				<ul className="grid gap-0.5">
					{NAV.map((item) => (
						<li key={item.to}>
							<NavLink
								to={item.to}
								end={item.to === '/'}
								onClick={onNavigate}
								className={({isActive}) => cn(
									'flex items-center gap-2.5 rounded-md px-2 py-1.5 text-[13px] text-sidebar-foreground transition-colors hover:bg-sidebar-accent hover:text-foreground',
									isActive && 'bg-sidebar-accent font-medium text-foreground shadow-[inset_2px_0_0_var(--tn-blue)]',
								)}
							>
								{({isActive}) => <><item.icon aria-hidden className={cn('size-4', isActive ? 'text-tn-blue' : 'text-muted-foreground')} />{item.label}</>}
							</NavLink>
						</li>
					))}
				</ul>
			</nav>
			<div className="flex items-center justify-between gap-2 border-t pt-3">
				<span className="px-1 text-xs text-dim">Admin</span>
				<Button variant="ghost" size="icon-sm" aria-label="Sign out" title="Sign out" onClick={onLogout}><LogOut /></Button>
			</div>
		</div>
	);
}

export function AppShell({onLogout}: {onLogout: () => void}) {
	const [open, setOpen] = useState(false);
	const {pathname} = useLocation();
	const current = NAV.find((n) => (n.to === '/' ? pathname === '/' : pathname.startsWith(n.to))) ?? NAV[0];
	return (
		<div className="min-h-dvh lg:grid lg:grid-cols-[14rem_1fr]">
			<aside className="sticky top-0 hidden h-dvh border-r border-sidebar-border lg:block"><Sidebar onLogout={onLogout} /></aside>
			<Sheet open={open} onOpenChange={setOpen}>
				<SheetContent side="left" className="w-64 border-sidebar-border p-0">
					<SheetTitle className="sr-only">Navigation</SheetTitle>
					<Sidebar onNavigate={() => setOpen(false)} onLogout={onLogout} />
				</SheetContent>
			</Sheet>
			<div className="min-w-0">
				<header className="sticky top-0 z-30 flex h-12 items-center gap-2 border-b bg-background/90 px-4 backdrop-blur lg:hidden">
					<Button variant="ghost" size="icon-sm" aria-label="Open navigation" onClick={() => setOpen(true)}><Menu /></Button>
					<LogoMark />
					<span className="text-sm font-medium">{current.label}</span>
				</header>
				<main className="mx-auto w-full max-w-[1280px] p-4 lg:p-8"><Outlet /></main>
			</div>
		</div>
	);
}
