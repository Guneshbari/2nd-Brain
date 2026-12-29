import React from "react";
import { getVaultIconById, type VaultIconConfig } from "../lib/vaultIcons";

interface VaultIconBadgeProps {
  config: VaultIconConfig | null;
  size?: number;
  className?: string;
}

export const VaultIconBadge: React.FC<VaultIconBadgeProps> = ({
  config,
  size = 30,
  className = "sb-vault-badge",
}) => {
  const iconSize = Math.max(11, Math.round(size * 0.54));

  if (config?.image) {
    return (
      <span
        className={className}
        style={{ width: size, height: size, borderRadius: Math.max(6, Math.round(size * 0.27)) }}
      >
        <img
          src={config.image}
          alt=""
          width={size}
          height={size}
          style={{ width: size, height: size, objectFit: "cover", display: "block" }}
        />
      </span>
    );
  }

  if (config?.icon) {
    const Icon = getVaultIconById(config.icon);
    return (
      <span
        className={className}
        style={{
          width: size,
          height: size,
          borderRadius: Math.max(6, Math.round(size * 0.27)),
          background: config.color,
          color: "#ffffff",
          borderColor: "rgba(255, 255, 255, 0.16)",
        }}
      >
        <Icon size={iconSize} strokeWidth={2} />
      </span>
    );
  }

  return (
    <span
      className={className}
      style={{ width: size, height: size, borderRadius: Math.max(6, Math.round(size * 0.27)) }}
    >
      <img src="/brand/2nd-brain-mark.svg" alt="" width={size - 2} height={size - 2} />
    </span>
  );
};
