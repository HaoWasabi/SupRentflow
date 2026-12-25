'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { useEffect } from 'react';
import {
  Home, Users, Building, FileText, Receipt, Wrench, User, Settings, KeyRound, DollarSign, ShieldCheck,
  type LucideIcon,
} from 'lucide-react';
import { cn } from '@/lib/utils';
import { useLanguageStore } from '@/zustand/language-tranlator';
import { refreshPermissionsIfStale, usePermissionStore } from '@/zustand/permission-store';

export interface NavItem {
  vietnam_name: string;
  english_name: string;
  href: string;
  icon: LucideIcon;
  /** Hiển thị trong thanh điều hướng chính */
  primary?: boolean;
  /** Ẩn mục khi thiếu MỌI quyền trong danh sách (chỉ để trải nghiệm; backend vẫn kiểm tra). */
  anyPermission?: string[];
}

export const navigation: NavItem[] = [
  { vietnam_name: 'Dashboard', english_name: 'Dashboard', href: '/', icon: Home, primary: true },
  { vietnam_name: 'Khách thuê', english_name: 'Tenants', href: '/tenants', icon: Users, primary: true, anyPermission: ['tenants.read'] },
  { vietnam_name: 'Phòng', english_name: 'Rooms', href: '/rooms', icon: Building, primary: true, anyPermission: ['rooms.read'] },
  { vietnam_name: 'Hợp đồng', english_name: 'Contracts', href: '/contracts', icon: FileText, primary: true, anyPermission: ['contracts.read'] },
  { vietnam_name: 'Hóa đơn', english_name: 'Invoices', href: '/invoices', icon: Receipt, primary: true, anyPermission: ['invoices.read'] },
  { vietnam_name: 'Phiếu thu', english_name: 'Receipts', href: '/receipt', icon: DollarSign, primary: true, anyPermission: ['receipts.read'] },
  { vietnam_name: 'Dịch vụ phòng', english_name: 'Room Services', href: '/room-services', icon: Wrench, primary: true, anyPermission: ['services.read', 'usage.read'] },
  {
    vietnam_name: 'Thành viên & vai trò', english_name: 'Members & roles', href: '/workspace', icon: ShieldCheck, primary: true,
    anyPermission: ['workspace.members.read', 'workspace.roles.read', 'audit.read'],
  },
  { vietnam_name: 'Thông tin cá nhân', english_name: 'Profile', href: '/user-profile', icon: User },
  { vietnam_name: 'Cài đặt', english_name: 'Settings', href: '/settings', icon: Settings },
  { vietnam_name: 'Đổi mật khẩu', english_name: 'Change Password', href: '/user-profile/change-password', icon: KeyRound },
];

/** Tìm mục điều hướng khớp nhất (đúng đường dẫn hoặc đường dẫn cha dài nhất). */
export function findNavItem(pathname: string | null): NavItem | undefined {
  if (!pathname) return undefined;
  const exact = navigation.find((n) => n.href === pathname);
  if (exact) return exact;
  return navigation
    .filter((n) => n.href !== '/' && pathname.startsWith(n.href + '/'))
    .sort((a, b) => b.href.length - a.href.length)[0];
}

export function isNavActive(pathname: string | null, href: string): boolean {
  if (!pathname) return false;
  return findNavItem(pathname)?.href === href;
}

function visible(item: NavItem, me: ReturnType<typeof usePermissionStore.getState>['me']): boolean {
  if (!item.anyPermission) return true;
  if (!me) return false;
  return me.role.isOwner || item.anyPermission.some((p) => me.permissions.includes(p));
}

export function NavLinks({ onNavigate }: { onNavigate?: () => void }) {
  const pathname = usePathname();
  const { language } = useLanguageStore();
  const me = usePermissionStore((s) => s.me);

  // Tải lại quyền khi đổi trang và khi quay lại tab, để đổi vai trò phản ánh lên giao diện.
  useEffect(() => {
    refreshPermissionsIfStale();
  }, [pathname]);
  useEffect(() => {
    const onFocus = () => refreshPermissionsIfStale();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, []);

  return (
    <nav aria-label={language === 'vi' ? 'Điều hướng chính' : 'Main navigation'} className="flex-1 px-4 py-4 space-y-1">
      {navigation.filter((n) => n.primary && visible(n, me)).map((item) => {
        const active = isNavActive(pathname, item.href);
        return (
          <Link
            key={item.href}
            href={item.href}
            onClick={onNavigate}
            aria-current={active ? 'page' : undefined}
            className={cn(
              'flex items-center gap-3 px-3 py-2 text-sm font-medium rounded-md transition-colors',
              'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500',
              active
                ? 'bg-blue-50 text-blue-700 border-r-2 border-blue-600'
                : 'text-gray-700 hover:bg-gray-50 hover:text-gray-900'
            )}
          >
            <item.icon className="h-5 w-5" aria-hidden="true" />
            {language === 'vi' ? item.vietnam_name : item.english_name}
          </Link>
        );
      })}
    </nav>
  );
}
