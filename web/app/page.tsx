'use client';

import { useEffect, useState, useCallback } from 'react';
import styles from './dashboard.module.css';

type Member = { name: string; github: string };
type Team = {
  id: number;
  name: string;
  repo: string;
  members: Member[];
  seat: string | null;
  project?: string;
};
type Config = {
  event: string;
  start: string;
  deadline: string;
  theme: string;
  teams: Team[];
  rules?: string[];
};

function parseDeadline(deadlineStr: string): Date {
  // Format: "YYYY-MM-DD HH:MM"
  return new Date(deadlineStr.replace(' ', 'T') + ':00');
}

function formatCountdown(deadline: Date): string {
  const now = new Date();
  const diff = deadline.getTime() - now.getTime();
  if (diff <= 0) return 'Deadline passed';

  const totalSecs = Math.floor(diff / 1000);
  const days = Math.floor(totalSecs / 86400);
  const hours = Math.floor((totalSecs % 86400) / 3600);
  const mins = Math.floor((totalSecs % 3600) / 60);
  const secs = totalSecs % 60;

  if (days > 0) {
    return `${days}d ${String(hours).padStart(2, '0')}h ${String(mins).padStart(2, '0')}m ${String(secs).padStart(2, '0')}s`;
  }
  return `${String(hours).padStart(2, '0')}h ${String(mins).padStart(2, '0')}m ${String(secs).padStart(2, '0')}s`;
}

function TeamCard({ team }: { team: Team }) {
  const submitted = team.repo && team.repo.trim() !== '';
  return (
    <div className={styles.card}>
      <div className={styles.cardHeader}>
        <h2 className={styles.teamName}>{team.name}</h2>
        {team.seat && <span className={styles.seat}>{team.seat}</span>}
      </div>

      <span className={submitted ? styles.badgeSubmitted : styles.badgePending}>
        {submitted ? '✓ Submitted' : '○ Pending'}
      </span>

      {submitted && (
        <a
          href={team.repo}
          target="_blank"
          rel="noopener noreferrer"
          className={styles.repoLink}
          title={team.repo}
        >
          {team.repo.replace(/^https?:\/\//, '').slice(0, 48)}
          {team.repo.replace(/^https?:\/\//, '').length > 48 ? '…' : ''}
        </a>
      )}

      <div className={styles.members}>
        {team.members.map((m, i) => (
          <div key={m.github || m.name} className={styles.member}>
            <span className={styles.memberIcon}>{i === 0 ? '👑' : '·'}</span>
            <span className={styles.memberName}>{m.name}</span>
            {m.github && (
              <a
                href={`https://github.com/${m.github}`}
                target="_blank"
                rel="noopener noreferrer"
                className={styles.memberGithub}
              >
                @{m.github}
              </a>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}

export default function DashboardPage() {
  const [config, setConfig] = useState<Config | null>(null);
  const [countdown, setCountdown] = useState('');
  const [error, setError] = useState('');

  const fetchTeams = useCallback(async () => {
    try {
      const res = await fetch('/api/teams');
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data: Config = await res.json();
      setConfig(data);
    } catch (e) {
      setError('Failed to load teams data.');
      console.error(e);
    }
  }, []);

  // Auto-refresh every 30 seconds
  useEffect(() => {
    fetchTeams();
    const interval = setInterval(fetchTeams, 30000);
    return () => clearInterval(interval);
  }, [fetchTeams]);

  // Live countdown every second
  useEffect(() => {
    if (!config) return;
    const deadline = parseDeadline(config.deadline);
    setCountdown(formatCountdown(deadline));
    const timer = setInterval(() => setCountdown(formatCountdown(deadline)), 1000);
    return () => clearInterval(timer);
  }, [config]);

  // Apply theme to body
  useEffect(() => {
    if (!config) return;
    const body = document.body;
    // Remove all theme classes
    body.classList.forEach((cls) => {
      if (cls.startsWith('theme-')) body.classList.remove(cls);
    });
    if (config.theme) body.classList.add(`theme-${config.theme}`);
  }, [config]);

  if (error) {
    return (
      <main className={styles.main}>
        <div className={styles.error}>{error}</div>
      </main>
    );
  }

  if (!config) {
    return (
      <main className={styles.main}>
        <div className={styles.loading}>Loading…</div>
      </main>
    );
  }

  const submitted = config.teams.filter((t) => t.repo && t.repo.trim() !== '').length;
  const pending = config.teams.length - submitted;

  return (
    <main className={styles.main}>
      <header className={styles.header}>
        <div className={styles.headerLeft}>
          <h1 className={styles.eventName}>{config.event}</h1>
          <div className={styles.countdownRow}>
            <span className={styles.countdownLabel}>Time remaining:</span>
            <span className={styles.countdown}>{countdown}</span>
          </div>
        </div>
        <a href="/admin" className={styles.adminLink}>Admin →</a>
      </header>

      <div className={styles.statsBar}>
        <div className={styles.stat}>
          <span className={styles.statNum}>{config.teams.length}</span>
          <span className={styles.statLabel}>Teams</span>
        </div>
        <div className={styles.statDivider} />
        <div className={styles.stat}>
          <span className={styles.statNum} style={{ color: 'var(--accent)' }}>{submitted}</span>
          <span className={styles.statLabel}>Submitted</span>
        </div>
        <div className={styles.statDivider} />
        <div className={styles.stat}>
          <span className={styles.statNum} style={{ color: '#e3b341' }}>{pending}</span>
          <span className={styles.statLabel}>Pending</span>
        </div>
      </div>

      <div className={styles.grid}>
        {config.teams.map((team) => (
          <TeamCard key={team.id} team={team} />
        ))}
      </div>
    </main>
  );
}
