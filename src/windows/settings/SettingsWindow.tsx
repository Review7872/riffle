import { useState } from "react";
import type { Settings } from "../../types";
import { t } from "../../i18n";
import { Icon, type IconName } from "../../components/ui";
import GeneralTab from "./GeneralTab";
import WindowTab from "./WindowTab";
import SourcesTab from "./SourcesTab";
import ItemsTab from "./ItemsTab";
import AboutTab from "./AboutTab";
import appIcon from "../../assets/app-icon.png";
import "./settings.css";

type TabKey = "general" | "window" | "sources" | "items" | "about";

export default function SettingsWindow({ settings }: { settings: Settings | null }) {
  const [tab, setTab] = useState<TabKey>("general");

  if (!settings) {
    return (
      <div className="settings settings--loading">
        <img className="settings__brand-mark" src={appIcon} alt="" />
        <span>{t("loading")}</span>
      </div>
    );
  }

  const tabs: { key: TabKey; label: string; icon: IconName }[] = [
    { key: "general", label: t("navGeneral"), icon: "sliders" },
    { key: "window", label: t("navWindow"), icon: "monitor" },
    { key: "sources", label: t("navSources"), icon: "layers" },
    { key: "items", label: t("navItems"), icon: "grid" },
    { key: "about", label: t("navAbout"), icon: "info" },
  ];

  return (
    <div className="settings">
      <aside className="settings__nav">
        <div className="settings__brand">
          <img className="settings__brand-mark" src={appIcon} alt="" />
          <div className="settings__brand-text">
            <span className="settings__brand-name">Riffle</span>
            <span className="settings__brand-sub">{t("brandTagline")}</span>
          </div>
        </div>
        <nav className="settings__nav-list">
          {tabs.map(({ key, label, icon }) => (
            <button
              key={key}
              type="button"
              className={`settings__nav-item${tab === key ? " is-active" : ""}`}
              onClick={() => setTab(key)}
            >
              <span className="settings__nav-rail" aria-hidden="true" />
              <Icon name={icon} size={18} className="settings__nav-icon" />
              <span>{label}</span>
            </button>
          ))}
        </nav>
      </aside>
      <main className="settings__main">
        <div className="settings__content">
          {tab === "general" && <GeneralTab settings={settings} />}
          {tab === "window" && <WindowTab settings={settings} />}
          {tab === "sources" && <SourcesTab settings={settings} />}
          {tab === "items" && <ItemsTab />}
          {tab === "about" && <AboutTab />}
        </div>
      </main>
    </div>
  );
}
