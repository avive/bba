// Shared docs sidebar loader (docs/agent-docs-site-spec.md §3.2).
// Fetches the immutable-cached `_astro/sidebar.<hash>.json` tree once and progressively replaces
// the minimal no-JS section nav with the full collapsible sidebar in exact nav.json order, using
// programmatic DOM construction only (no raw HTML string sinks), preserving `.hg-page-sections`
// scrollspy nodes, keyboard focus, and Starlight's `sl-sidebar-state` sessionStorage persistence.
(() => {
	const persist = document.querySelector('sl-sidebar-state-persist[data-sidebar-src]');
	if (!persist) return;
	const src = persist.getAttribute('data-sidebar-src');
	const oldList = persist.querySelector('[data-hg-sidebar-list]');
	if (!src || !oldList) return;

	const expectedHash = persist.dataset.hash || '';
	const currentPath = normalizeHref(persist.dataset.currentPath || location.pathname);
	const allIndexHref = persist.dataset.allHref || '';
	const STORAGE_KEY = 'sl-sidebar-state';
	const SVG_NS = 'http://www.w3.org/2000/svg';
	const CARET_PATH =
		'm14.83 11.29-4.24-4.24a1 1 0 1 0-1.42 1.41L12.71 12l-3.54 3.54a1 1 0 0 0 0 1.41 1 1 0 0 0 .71.29 1 1 0 0 0 .71-.29l4.24-4.24a1.002 1.002 0 0 0 0-1.42Z';

	function normalizeHref(href) {
		if (!href || href === '/') return '/';
		return href.endsWith('/') ? href : `${href}/`;
	}

	function isSafeRelativeHref(href) {
		return typeof href === 'string' && href.startsWith('/') && !href.startsWith('//');
	}

	function containsCurrent(items) {
		for (const item of items) {
			if (Array.isArray(item.items)) {
				if (containsCurrent(item.items)) return true;
			} else if (isSafeRelativeHref(item.href) && normalizeHref(item.href) === currentPath) {
				return true;
			}
		}
		return false;
	}

	function readStoredState() {
		try {
			if (!matchMedia('(min-width: 50em)').matches) return null;
			const raw = sessionStorage.getItem(STORAGE_KEY);
			const parsed = JSON.parse(raw || '0');
			if (!parsed || parsed.hash !== expectedHash || !Array.isArray(parsed.open)) return null;
			return parsed;
		} catch {
			return null;
		}
	}

	function createCaretSvg() {
		const svg = document.createElementNS(SVG_NS, 'svg');
		svg.setAttribute('aria-hidden', 'true');
		svg.setAttribute('class', 'caret');
		svg.setAttribute('width', '16');
		svg.setAttribute('height', '16');
		svg.setAttribute('viewBox', '0 0 24 24');
		svg.setAttribute('fill', 'currentColor');
		const path = document.createElementNS(SVG_NS, 'path');
		path.setAttribute('d', CARET_PATH);
		svg.appendChild(path);
		return svg;
	}

	function buildSidebar(items, storedState) {
		let groupIndex = 0;
		let currentLink = null;
		let currentLi = null;

		function renderList(entries, nested) {
			const ul = document.createElement('ul');
			if (!nested) ul.className = 'top-level';
			for (const entry of entries) {
				if (!entry || typeof entry !== 'object') continue;
				const li = document.createElement('li');
				if (Array.isArray(entry.items)) {
					const idx = groupIndex++;
					const details = document.createElement('details');
					const hasCurrent = containsCurrent(entry.items);
					const storedOpen = storedState && typeof storedState.open[idx] === 'boolean' ? storedState.open[idx] : null;
					details.open = hasCurrent || (storedOpen !== null ? storedOpen : !entry.collapsed);

					const summary = document.createElement('summary');
					const groupLabel = document.createElement('span');
					groupLabel.className = 'group-label';
					const labelSpan = document.createElement('span');
					labelSpan.className = 'large';
					labelSpan.textContent = String(entry.label ?? '');
					groupLabel.appendChild(labelSpan);
					summary.appendChild(groupLabel);
					summary.appendChild(createCaretSvg());
					details.appendChild(summary);

					// Matches Starlight's SidebarPersistState.js click delegation so group open/close
					// state persists across navigations in sessionStorage.
					const restorePoint = document.createElement('sl-sidebar-restore');
					restorePoint.dataset.index = String(idx);
					details.appendChild(restorePoint);

					details.appendChild(renderList(entry.items, true));
					li.appendChild(details);
				} else if (isSafeRelativeHref(entry.href)) {
					const a = document.createElement('a');
					a.setAttribute('href', entry.href);
					if (!nested) a.className = 'large';
					const isCurrent = normalizeHref(entry.href) === currentPath;
					if (isCurrent) {
						a.setAttribute('aria-current', 'page');
						currentLink = a;
						currentLi = li;
					}
					const span = document.createElement('span');
					span.textContent = String(entry.label ?? '');
					a.appendChild(span);
					li.appendChild(a);
				} else {
					continue;
				}
				ul.appendChild(li);
			}
			return ul;
		}

		const rootUl = renderList(items, false);
		rootUl.setAttribute('data-hg-sidebar-list', '');

		// When viewing the standalone full-index page (/docs/all/), highlight it at the bottom so
		// aria-current="page" and nested .hg-page-sections stay anchored in the sidebar.
		if (!currentLi && isSafeRelativeHref(allIndexHref) && normalizeHref(allIndexHref) === currentPath) {
			const li = document.createElement('li');
			li.className = 'hg-sidebar-all';
			const a = document.createElement('a');
			a.setAttribute('href', allIndexHref);
			a.setAttribute('aria-current', 'page');
			const span = document.createElement('span');
			span.textContent = 'All docs pages';
			a.appendChild(span);
			li.appendChild(a);
			rootUl.appendChild(li);
			currentLink = a;
			currentLi = li;
		}

		return { rootUl, currentLink, currentLi };
	}

	function scrollCurrentIntoSidebar(scroller, link) {
		if (!scroller || !link || !matchMedia('(min-width: 50em)').matches) return;
		const scrollerRect = scroller.getBoundingClientRect();
		const linkRect = link.getBoundingClientRect();
		if (scrollerRect.height <= 0) return;
		if (linkRect.top < scrollerRect.top || linkRect.bottom > scrollerRect.bottom) {
			const offset = linkRect.top - scrollerRect.top + scroller.scrollTop - scrollerRect.height / 3;
			scroller.scrollTop = Math.max(0, offset);
		}
	}

	fetch(src, { mode: 'cors', credentials: 'same-origin' })
		.then((res) => {
			if (!res.ok) throw new Error(`sidebar HTTP ${res.status}`);
			return res.json();
		})
		.then((data) => {
			if (!data || !Array.isArray(data.items)) return;
			const activeEl = document.activeElement;
			const focusedHref =
				activeEl instanceof HTMLAnchorElement && oldList.contains(activeEl) ? activeEl.getAttribute('href') : null;
			const existingSections = persist.querySelector('.hg-page-sections');
			const storedState = readStoredState();
			const { rootUl, currentLink, currentLi } = buildSidebar(data.items, storedState);

			// Move the exact live `.hg-page-sections` DOM node (rather than cloning) so chrome.js's
			// scrollspy keeps updating `aria-current="true"` on the same anchor elements.
			if (existingSections && currentLi) {
				currentLi.appendChild(existingSections);
			}

			oldList.replaceWith(rootUl);
			persist.dataset.sidebarLoaded = 'true';

			if (focusedHref) {
				const replacement = [...rootUl.querySelectorAll('a[href]')].find((a) => a.getAttribute('href') === focusedHref);
				(replacement || currentLink)?.focus();
			}

			const scroller = document.getElementById('starlight__sidebar');
			if (scroller && storedState && typeof storedState.scroll === 'number' && storedState.scroll > 0) {
				scroller.scrollTop = storedState.scroll;
			} else {
				scrollCurrentIntoSidebar(scroller, currentLink);
			}
		})
		.catch(() => {
			// Keep the minimal static no-JS section nav and `/docs/all/` link intact on any failure.
		});
})();
