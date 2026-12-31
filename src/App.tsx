import React, { useEffect, useMemo } from 'react';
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
import { listHistory } from '@/hooks/useHintIpc';
import type { FloatingView } from '@/types';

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
  const { activeTab, setHistory, history } = useAppStore();
  const view = useMemo(() => resolveView(), []);

  useEffect(() => {
    initDomPreferences();
  }, []);

  useEffect(() => {
    if (view === 'main' && history.length === 0) {
      listHistory().then((items) => {
        if (items.length > 0) setHistory(items);
      });
    }
  }, [view, history.length, setHistory]);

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
      {activeTab === 'translator' && <TranslatorPane />}
      {activeTab === 'dictionary' && <DictionaryView />}
      {activeTab === 'pdf' && <PdfSideBySide />}
      {activeTab === 'history' && <HistoryView />}
      {activeTab === 'models' && <ModelManager />}
      {activeTab === 'settings' && <SettingsView />}
    </AppShell>
  );
};

export default App;
