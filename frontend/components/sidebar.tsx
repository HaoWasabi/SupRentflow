'use client';

import { Building2 } from 'lucide-react';
import { NavLinks } from '@/components/nav-items';

export function Sidebar() {
    return (
        <aside className="hidden lg:flex h-screen w-64 flex-col fixed left-0 top-0 bg-white border-r border-gray-200">
            <div className="flex items-center gap-2 px-6 py-4 border-b border-gray-200">
                <Building2 className="h-8 w-8 text-blue-600" aria-hidden="true" />
                <div>
                    <h1 className="text-xl font-bold text-gray-900">SoTroOnline</h1>
                    <p className="text-xs text-gray-500">Property Management</p>
                </div>
            </div>
            <NavLinks />
        </aside>
    );
}
