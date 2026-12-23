import {StrictMode} from 'react';
import {createRoot} from 'react-dom/client';
import {Toaster} from 'sonner';
import {TooltipProvider} from '@/components/ui/tooltip';
import {App} from './App';
import './index.css';

createRoot(document.getElementById('root')!).render(
	<StrictMode>
		<TooltipProvider>
			<App />
			<Toaster
				theme="dark"
				position="bottom-right"
				style={{'--normal-bg': 'var(--tn-raised)', '--normal-text': 'var(--tn-fg)', '--normal-border': 'var(--tn-border-strong)'} as React.CSSProperties}
			/>
		</TooltipProvider>
	</StrictMode>,
);
