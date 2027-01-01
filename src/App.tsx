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
import { OnboardingTour } from '@/components/tour/OnboardingTour';
import { initDomPreferences, useAppStore } from '@/store/useAppStore';
import {
  getAppStatus,
  isTauriRuntime,
  listHistory,
  listKeybindings,
} from '@/hooks/useHintIpc';
import type { FloatingView } from '@/types';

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

export const App: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    setPendingTranslatorText,
    updateTyping,
    setAutostart,
    setSmartRouting,
    syncPreferencesFromStorage,
    setKeybindings,
    pushToast,
    setHistory,
    history,
  } = useAppStore();
  const view = useMemo(() => resolveView(), []);

  useEffect(() => {
    initDomPreferences();
  }, []);

  // Keep ALL windows (main + SuggestionBar + TranslationPopup + RegionCapture)
  // synced instantly whenever theme, custom colors, or fonts change.
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === 'hint-ui-preferences-v3') {
        syncPreferencesFromStorage();
      }
    };
    window.addEventListener('storage', onStorage);

    let unlisten: (() => void) | undefined;
    if (isTauriRuntime()) {
      void (async () => {
        try {
          const { listen } = await import('@tauri-apps/api/event');
          unlisten = await listen('hint://preferences-updated', () => {
            syncPreferencesFromStorage();
          });
        } catch {
          // ignore
        }
      })();
    }
    return () => {
      window.removeEventListener('storage', onStorage);
      if (unlisten) unlisten();
    };
  }, [syncPreferencesFromStorage]);

  useEffect(() => {
    if (view !== 'main') return;
    void getAppStatus().then((st) => {
      if (!st) return;
      if (typeof st.autostart_enabled === 'boolean') setAutostart(st.autostart_enabled);
      if (typeof st.smart_routing === 'boolean') setSmartRouting(st.smart_routing);
      const patch: {
        enabled?: boolean;
        wordSegmentation?: boolean;
        codeAwareMode?: 'auto_pause' | 'code_keywords_only';
      } = {};
      if (typeof st.typing_enabled === 'boolean') patch.enabled = st.typing_enabled;
      if (typeof st.word_segmentation === 'boolean') {
        patch.wordSegmentation = st.word_segmentation;
      }
      if (
        st.code_aware_mode === 'auto_pause' ||
        st.code_aware_mode === 'code_keywords_only'
      ) {
        patch.codeAwareMode = st.code_aware_mode;
      }
      if (Object.keys(patch).length > 0) updateTyping(patch);
    });
  }, [view, setAutostart, setSmartRouting, updateTyping]);

  useEffect(() => {
    if (view === 'main') {
      listKeybindings().then((bindings) => {
        if (bindings && bindings.length > 0) setKeybindings(bindings);
      });
    }
  }, [view, setKeybindings]);

  useEffect(() => {
    if (view !== 'main' || !isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        unlisten = await listen<{ text?: string }>('hint://open-in-translator', (ev) => {
          const text = ev.payload?.text?.trim() ?? '';
          if (text) {
            setPendingTranslatorText(text);
          }
          setActiveTab('translator');
        });
      } catch {
        // ignore
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [view, setActiveTab, setPendingTranslatorText]);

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
    <>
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
      <OnboardingTour />
    </>
  );
};

export default App;
