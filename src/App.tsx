import React, { Component, useEffect, useMemo } from 'react';
import { AppShell } from '@/components/layout/AppShell';
import { TranslatorPane } from '@/components/translator/TranslatorPane';
import { DictionaryView } from '@/components/dictionary/DictionaryView';
import { PdfSideBySide } from '@/components/pdf/PdfSideBySide';
import { HistoryView } from '@/components/history/HistoryView';
import { ModelManager } from '@/components/models/ModelManager';
import { SettingsView } from '@/components/settings/SettingsView';
import { TranslationPopup } from '@/components/floating/TranslationPopup';
import { SuggestionBar } from '@/components/floating/SuggestionBar';
import { RegionCapture } from '@/components/floating/RegionCapture';
import { initDomPreferences, useAppStore } from '@/store/useAppStore';
import { isTauriRuntime, listHistory, listKeybindings } from '@/hooks/useHintIpc';
import type { FloatingView, ShortcutAction } from '@/types';

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

class ViewErrorBoundary extends Component<
  { children: React.ReactNode; resetKey: string },
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { hasError: false, message: '' };

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    return {
      hasError: true,
      message: error instanceof Error ? error.message : String(error),
    };
  }

  componentDidUpdate(prevProps: { resetKey: string }) {
    if (prevProps.resetKey !== this.props.resetKey && this.state.hasError) {
      this.setState({ hasError: false, message: '' });
    }
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="p-6 rounded-2xl border border-rose-500/30 bg-rose-500/10 space-y-3">
          <h3 className="text-base font-bold text-rose-600 dark:text-rose-300">
            حدث خطأ أثناء عرض هذه الصفحة / View Render Error
          </h3>
          <p dir="ltr" className="text-xs font-mono text-[var(--text-muted)] break-all">
            {this.state.message}
          </p>
          <button
            type="button"
            onClick={() => this.setState({ hasError: false, message: '' })}
            className="px-3.5 py-1.5 rounded-xl bg-[var(--brand-primary)] text-white text-xs font-semibold"
          >
            إعادة المحاولة / Retry
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

function resolveView(): FloatingView {
  if (typeof window === 'undefined') return 'main';
  const params = new URLSearchParams(window.location.search);
  const view = params.get('view');
  if (
    view === 'translation-popup' ||
    view === 'suggestion-bar' ||
    view === 'region-capture'
  ) {
    return view;
  }
  return 'main';
}

function matchesMouseShortcut(spec: string, e: MouseEvent): boolean {
  const tokens = spec
    .split('+')
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);
  if (tokens.length < 2) return false;

  const expectedBtn = tokens.find((t) =>
    [
      'click',
      'leftclick',
      'lclick',
      'mouse1',
      'rightclick',
      'rclick',
      'mouse2',
      'middleclick',
      'mclick',
      'mouse3',
    ].includes(t)
  );
  if (!expectedBtn) return false;

  const btnMatch =
    (e.button === 0 && ['click', 'leftclick', 'lclick', 'mouse1'].includes(expectedBtn)) ||
    (e.button === 2 && ['rightclick', 'rclick', 'mouse2'].includes(expectedBtn)) ||
    (e.button === 1 && ['middleclick', 'mclick', 'mouse3'].includes(expectedBtn));
  if (!btnMatch) return false;

  const needCtrl = tokens.includes('ctrl') || tokens.includes('control');
  const needAlt = tokens.includes('alt');
  const needShift = tokens.includes('shift');
  const needMeta = tokens.includes('win') || tokens.includes('super') || tokens.includes('meta');

  return (
    e.ctrlKey === needCtrl &&
    e.altKey === needAlt &&
    e.shiftKey === needShift &&
    e.metaKey === needMeta &&
    (needCtrl || needAlt || needShift || needMeta)
  );
}

export const App: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    setPendingTranslatorText,
    updateTyping,
    typing,
    keybindings,
    setKeybindings,
    pushToast,
    setHistory,
    history,
  } = useAppStore();
  const view = useMemo(() => resolveView(), []);

  useEffect(() => {
    initDomPreferences();
  }, []);

  useEffect(() => {
    if (view === 'main') {
      listKeybindings().then((bindings) => {
        if (bindings && bindings.length > 0) setKeybindings(bindings);
      });
    }
  }, [view, setKeybindings]);

  useEffect(() => {
    if (view !== 'main') return;
    let suppressNextContextMenu = false;

    const triggerAction = (action: ShortcutAction) => {
      if (action === 'instant_translate') {
        const selected = window.getSelection()?.toString().trim() ?? '';
        if (selected) {
          setPendingTranslatorText(selected);
        }
        setActiveTab('translator');
        pushToast(selected ? `↗ ${selected.slice(0, 40)}` : 'Translator', 'info');
      } else if (action === 'toggle_typing') {
        updateTyping({ enabled: !typing.enabled });
      } else if (action === 'toggle_window') {
        setActiveTab('translator');
      } else if (action === 'ocr_capture') {
        pushToast('OCR Capture', 'info');
      }
    };

    const handleMouseDown = (e: MouseEvent) => {
      if (!e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) return;
      if ((e.target as HTMLElement | null)?.closest?.('[data-shortcut-capturing="true"]')) return;
      const hit = keybindings.find((kb) => kb.enabled && matchesMouseShortcut(kb.shortcut, e));
      if (!hit) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.button === 2) {
        suppressNextContextMenu = true;
      }
      triggerAction(hit.action);
    };

    const handleContextMenu = (e: MouseEvent) => {
      if (suppressNextContextMenu) {
        suppressNextContextMenu = false;
        e.preventDefault();
        e.stopPropagation();
      }
    };

    window.addEventListener('mousedown', handleMouseDown, true);
    window.addEventListener('contextmenu', handleContextMenu, true);
    return () => {
      window.removeEventListener('mousedown', handleMouseDown, true);
      window.removeEventListener('contextmenu', handleContextMenu, true);
    };
  }, [view, keybindings, typing.enabled, setActiveTab, setPendingTranslatorText, updateTyping, pushToast]);

  useEffect(() => {
    if (view === 'main' && history.length === 0) {
      listHistory().then((items) => {
        if (items.length > 0) setHistory(items);
      });
    }
  }, [view, history.length, setHistory]);

  useEffect(() => {
    if (view !== 'main' || !isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        unlisten = await listen<boolean>('hint://typing-toggled', (ev) => {
          const enabled = Boolean(ev.payload);
          updateTyping({ enabled });
          pushToast(
            enabled
              ? 'مساعد الكتابة: مفعّل'
              : 'مساعد الكتابة: متوقف مؤقتاً',
            enabled ? 'success' : 'info'
          );
        });
      } catch {
        // ignore
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [view, updateTyping, pushToast]);

  useEffect(() => {
    if (view !== 'main' || !isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void (async () => {
      try {
        const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
        unlisten = await getCurrentWebviewWindow().onDragDropEvent((event) => {
          if (event.payload.type === 'drop' && event.payload.paths.length > 0) {
            window.dispatchEvent(
              new CustomEvent('hint-native-file-drop', {
                detail: { paths: event.payload.paths },
              })
            );
          }
        });
      } catch {
        // ignore if webview drag-drop API unavailable
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [view]);

  if (view === 'translation-popup') {
    return <TranslationPopup />;
  }
  if (view === 'suggestion-bar') {
    return <SuggestionBar />;
  }
  if (view === 'region-capture') {
    return <RegionCapture />;
  }

  return (
    <AppShell>
      <ViewErrorBoundary resetKey={activeTab}>
        <div className={activeTab === 'translator' ? 'block' : 'hidden'}>
          <TranslatorPane />
        </div>
        <div className={activeTab === 'dictionary' ? 'block' : 'hidden'}>
          <DictionaryView />
        </div>
        <div className={activeTab === 'pdf' ? 'block' : 'hidden'}>
          <PdfSideBySide />
        </div>
        <div className={activeTab === 'history' ? 'block' : 'hidden'}>
          <HistoryView />
        </div>
        <div className={activeTab === 'models' ? 'block' : 'hidden'}>
          <ModelManager />
        </div>
        <div className={activeTab === 'settings' ? 'block' : 'hidden'}>
          <SettingsView />
        </div>
      </ViewErrorBoundary>
    </AppShell>
  );
};

export default App;
